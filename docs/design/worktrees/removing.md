# Removing a worktree

What a removal asks, what it refuses, and the order it takes things away in.

## What it asks

- **A removal reads its worktree first**, however slow the checkout and whether
  or not its row is on screen. A row's own status can be as old as ten times a
  slow read, and a dialog built on it could warn of nothing while Remove deleted
  edits.
- **With the confirmation off and the branch's fate set there is nothing to
  ask**, so the removal starts at once, unless the default branch is not yet
  known.
- **A read that lands under a dialog already up, or after another removal was
  asked for, opens nothing**, or the click meant for one dialog would confirm
  the other. A click repeated while its read runs starts none.
- **The branch deleted is the one the question named**, and the hooks are told
  that one, though a `git checkout` has since put the worktree on another.
- **A removal waits three seconds for its read, then asks anyway**, saying the
  changes could not be read, as `git status` never answers on a dead mount. A
  removal asked again waits on the read under way rather than start another git
  there. Cost: on a large repository a status slower than that opens the dialog
  without its count.
- **Whether a removal asks at all is a global setting**, as it is about the
  person and not the repository. It still asks about the branch, the one part
  the sidebar cannot undo, unless a second global setting always deletes it.
- **A detached worktree's commits on no branch are always asked about**, even
  with the confirmation off. The worktree's record holds the only `HEAD` and
  reflog, so removing it leaves them with nothing pointing at them.
  `worktrees remove` is refused over them without `--force`.
- **The question counts only terminals whose shell runs**, as a pane not opened
  since the relaunch has none to lose. On a remote host every saved pane counts:
  its shells outlive the app and may be running unseen.

## What it refuses

- **A worktree holding another worktree, or a submodule with work, is refused.**
  The Trash would take the inner worktree's uncommitted files, and git's record
  holds the submodule's repository with its unpushed commits. It is refused
  before the pre-delete hook runs, as that hook may drop a database.
- **A submodule's work is a change, an untracked file, or a commit on none of
  its remotes**, a stash's included, at any depth. Every submodule in the record
  is read, as one outlives a branch without it and a `deinit`. A shallow clone's
  cut-off commits count as on the remote they came from, or a `--depth`
  submodule pinned behind its tip would be refused every time.
- **A submodule holding nothing else is let through.** `git worktree remove`
  refuses any populated submodule, so every worktree of a repository with one
  would need `git submodule deinit --all` first. That deletes ignored build
  output for good, and before a pre-delete hook that may still fail, where the
  Trash keeps it.
- **The main worktree and a bare repository are refused by the removal itself**,
  as well as hidden from the menu: a script asks for one too, and the Trash
  would take `.git` with it.
- **A submodule's path is everything after the first tab of its index entry**,
  as a path may hold a tab itself. Read after the last, `sub\tx` would be taken
  for an empty submodule `x`, and the removal would take its repository.

## The Trash

- **A removed worktree goes to the Trash**, so removing the wrong one can be
  undone. `git worktree remove` refuses a dirty tree, and forced it deletes the
  files.
- **A Trash that refuses falls back to deletion**, its reason logged. Cost: on
  such a volume there is nothing to recover.
- **A global setting deletes outright instead**; the Trash stays the default. A
  tree with a large `node_modules` or build output fills the Trash, and emptying
  it takes as long as the move saved. It is about the machine, not the
  repository, so no project overrides it.
- **Trash and fallback run in the host's daemon**, so the window never waits on
  them: a share with no trash folder walks a dependency tree for as long as it
  takes.
- **git's record goes only after the Trash has the directory**, as removing the
  record deletes a directory still there. A Trash that returned with the
  directory in place is a failed removal.
- **A directory that is not the worktree's checkout is never trashed**: a stale
  record's path may since hold a folder of notes or a clone. Only the record
  goes, and neither delete hook runs, as each is handed that path.
- **The `.git` file git wrote there decides whether it is the checkout**, by
  whether it points under the project's common directory. git failing inside the
  directory does not decide it: a `safe.directory` refusal or a timeout says
  nothing about whose it is.
- **The worktree's lock is never taken off before the Trash**, so a Trash that
  refuses leaves the worktree as it was, its lock's reason included.
- **A directory that appears while the pre-delete hook runs is judged as one
  there at the start.** If it is not the checkout, it is left, only the record
  goes and no post-delete hook runs. If it is, and holds another worktree or a
  submodule's work, the removal is refused.

## git's record

- **A stale record is forgotten by deleting its directory under the common
  `.git`**, the one whose `gitdir` names the path, as `git worktree prune` does.
  Where git cannot say where that is, or the system refuses the delete, the
  removal fails in their words.
- **A path now holding a `.git` keeps its record**, as prune would keep it: that
  is another repository, and the removal fails saying the directory was left.
- **A record git will neither remove nor prune is a failure of its own**, told
  apart from the Trash refusing, as here the directory has gone.
- **Prune is only the fallback, for a path git cannot match.** It forgets every
  record whose directory is away, an unmounted drive's included, and
  `git worktree repair` does not bring that one back.
- **Prune's exit is not the answer**, as it exits zero whether or not it took
  this record. The app lists the worktrees again and fails the removal if the
  path is still there. Otherwise it would go on to run the post-delete hook and
  delete the branch of a worktree still on record.
- **A list git will not answer, or that names no worktree at all, counts as
  still on record** for the same reason.
- **A list that does not name the project's own path proves nothing.** With the
  project's `.git` gone, git answers for an enclosing repository, and the branch
  deleted next would be that repository's one of the same name. For the same
  reason a failed remove checks that the project's own git answers before it
  prunes.

## The branch

- **The branch goes last, after the post-delete hook**, so a hook that pushes it
  still finds it.
- **The default branch and the one the repository's `HEAD` names are never
  deleted**, `worktrees remove --delete-branch` included. A bare clone's `HEAD`
  is a branch no checkout holds, and `branch -d` measures merged against `HEAD`,
  so removing the trunk's worktree would delete `main` with its unpushed
  commits. Where git cannot say which branch either is, none is deleted.
- **`HEAD` is read as a full ref name**, as `rev-parse --abbrev-ref` says
  `heads/main` beside a tag `main`, which would look like another branch.
- **Force Deletion uses `-D` only while the branch is where git refused it.** If
  it gained a commit while the alert stood, `-d` judges it again and the alert
  comes back saying what it holds now.

## Stages and runtime state

- **A stage that ends with its worktree gone takes its entry with it.** Stages
  are keyed by path, so a worktree made again at that path would inherit it. A
  failure then says nothing (hooks.md). An entry left behind would read as busy:
  no shell opens there and removal is refused.
- **Forgetting a worktree drops the entry and stops the stage**, as the pane's
  Cancel would, or a hook left running in a directory removed in a terminal
  would alert about a worktree that is not there.
- **A removal's row outlives git's record until the removal ends**, though a
  refresh finds the record gone within a quarter second. Dropping the row would
  end the post-delete hook. Kept, it has its pane and Cancel and its port block,
  and removing the project ends it.
- **That holds only from the record's removal on.** A pre-delete hook whose
  worktree goes outside the app ends with its row.
- **Everything the app remembers of a worktree while it runs is dropped in one
  place**, keyed by path, and a collection added later is registered there. A
  dialog missed there would stay up over a worktree removed outside the app, and
  its Confirm would run a removal on a path git no longer lists.
