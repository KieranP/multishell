# Creating a worktree

The New Worktree sheet, the `git worktree add` it runs, and what a row shows
while it runs.

## The New Worktree sheet

- **"Based on" starts on the default branch**, the one the merged badge measures
  against. Starting on the main checkout's branch would cut every new worktree
  from whatever that checkout was last switched to.
- **A sheet opened before the project's first branch scan runs that scan
  itself.** Where git cannot list the branches, as beside a ref whose commit is
  gone, the default branch last scanned stands.
- **`multishell worktrees add` without `--from` starts where the sheet would**,
  since an agent calling it has no picker to correct.
- **New Worktree always opens, even with nothing selected**, and the project is
  picked in it.
- **The sheet asks whether the first tab starts an agent**, and its answer
  stands over the create settings.
- **The sheet is laid out as macOS's grouped form, on Linux too**, its sizes and
  tints read off AppKit's on macOS 27. Its ground is the base theme's, as every
  sheet's is, and a pop-up's list opens under its value, not over it.
- **In a window too short for a sheet its rows scroll between its title and its
  buttons**, which stay put. A sheet is drawn inside the window, whose smallest
  size would cut Create off. The field with the keyboard is scrolled into view,
  and a scroll closes an open pop-up list, which would leave its button.
- **The sheet holds the keyboard itself where no field can**, or Return and
  Escape would do nothing with an existing branch picked or no project to pick.
- **The sheet says why it has no branches**, a host away or what git said, and
  reads them once the host is back. A grey Create would not explain itself.
- **A create its host could not be asked for keeps the sheet up** as typed, with
  the keyboard back in its field (remote-hosts.md).
- **The sheet closes when the project it was opened for is removed**, whichever
  is picked by then. Where only the picked one is removed, the picker goes
  blank.
- **With no agent to offer, the create settings decide the first tab.** Until
  the read of the login shell's PATH has answered the sheet offers none, and
  taking that for "shell" would turn auto-start off for a worktree created
  early.
- **The project's own agent takes the picker as soon as that read offers it.**
  Before it only a typed custom command is offered, and the sheet would start
  that in the agent's place. An agent the user picked stays while it is offered.

## Branch names

- **A branch name git would reject is refused before anything runs**, or the
  pre-create hook would run for a create git then refuses. The sheet judges the
  name with the project's prefix added, as git sees it: `kp.` and `lock` make
  `kp.lock`, which git refuses.
- **So is a new branch whose name an existing branch blocks**, by being the same
  or by being a folder of it or in it (`feat` beside `feat/x`). Names are
  compared as a case-blind disk folds them, where `Feat`'s ref file is `feat`'s
  and `STRASSE`'s is `straße`'s, except in a reftable repository. The alert
  names the branch as git holds it.
- **The rules are git's own, written here** rather than asked of git, as the
  sheet checks on every keystroke. The rules about slashes that apply only to a
  full ref name are left out.
- **The sheet's field turns unusual characters into dashes as they arrive**, so
  a pasted `Admin::UsersController#index` reads `Admin-UsersController-index`.
  This covers more than git's list, so a `#` goes too. Rules a half-typed name
  breaks, such as `..` or a trailing `.`, are left to the warning.
- **Trailing spaces stay until a word follows**, as a paste often ends in one,
  and creating drops them.
- **Only the field rewrites a name.** One from the command line is refused
  instead.
- **The field makes the fix as part of each edit**, waiting while an input
  method is composing, so one undo takes back a pasted name whole.
- **An existing branch is held to the same rules**, or a command naming none
  would run the pre-create hook first. Cost: a detached checkout git would have
  allowed is refused too.

## The add

- **A create looks for its project again after each wait before git runs.** One
  removed meanwhile would leave a branch made for nothing.
- **A create at a path a removal is running on is refused**, at any stage of it.
  The removal can drop git's record while the create's own pre-create hook runs,
  and git would then add at a path whose row and port are still the removal's.
- **The container directory is git's to make**, so a refused add leaves no empty
  directories behind.
- **The add has no time limit**: a checkout takes as long as the repository is
  big.
- **The add checks out with one worker per core** (`checkout.workers=0`), git's
  default being one. Nearly all of an add is writing files: on 9,467 files it
  went from 2.8 s to 1.2 s cold and 1.4 s to 0.9 s warm. A count the user set
  wins. git stays on one worker below 100 files.
- **A new worktree's index is refreshed once**, before any terminal opens. git
  trusts no file dated in the second its index was written in, and a status that
  takes no locks never writes the index back, so every poll would read the whole
  tree again, ten times slower. It is the one write git does outside a user's
  command.
- **Files dated in that second are first dated one earlier.** Waiting for it to
  pass instead kept the sheet up to a second longer. An edit made in the same
  second still shows, as its date then differs from the one the index holds.
- **A Cancel during that refresh takes the worktree back**, though git has
  finished. So does one that lands as git is exiting. Otherwise a create the
  user cancelled would be selected and run its post-create hook.
- **Removing a project stops its creates**, a command line's too, or the add
  would land a worktree nothing in the app lists.

## An add stopped or refused

- **What ends an add that hangs is the sheet's Cancel.** git takes back the
  directory and its record but not a new branch. So a stopped add deletes the
  branch it made, where no worktree lists it, and the empty directories it made,
  or the same name could not be tried again. A checkout ended early can leave
  the branch locked for good. The stopped add waits until every process of that
  git has been killed, then removes the lock.
- **A refused add deletes its new branch too.** git makes the branch before it
  checks the path, so a directory already there would leave a branch with no
  worktree.
- **A stopped add takes back only a worktree git did not list at that path
  before**, and never one there on another branch, which is another create's.
  git lets go of a registered worktree whose directory is away without being
  forced, so undoing git's refusal of such a path would lose the user's record.
  Cost: an empty directory the user made there goes too, as git fills one.
- **That question ignores case on a case-blind disk**, as git does with a path
  it is given there. The disk is judged by whether git's own `HEAD` or `.git` is
  also found under another case.
- **A worktree git lists after its add failed is taken as made.** git exits with
  a failing `post-checkout` hook's status once the checkout is done, as husky's
  failed install does, and the file lists, the post-create hook and the first
  tab still have to follow.
- **Listed paths are compared by their real path through the part that exists.**
  A path that is gone does not resolve, so its `/var` would not match the
  `/private/var` git lists.

## A row while its tree is being written

- **A create has no row until git lists its worktree.** The sheet stays up with
  the step and its Cancel, and the detail area keeps the worktree it showed. The
  new one is then selected, leaving the dashboard, and its pane shows the rest
  of its setup.
- **A create from the command line shows nowhere until then**, and ending the
  command is its Cancel.
- **A row whose create still runs cannot be removed.** git lists it before its
  checkout ends, and a removal would trash the directory git is writing. An add
  run in a terminal is held the same way, by git's own `initializing` mark.
- **A tree still being built wears no badge**, as status would count every file
  not there yet. So status is skipped while an add, a create's stage or a
  removal's stage is writing. A failed stage waiting for its Dismiss writes
  nothing, so it does not count.
- **A new claim on a path forgets its status and merged badge**, as they were of
  the last checkout there.
- **A stage on a listed worktree keeps both and asks git nothing new**, or a
  removal would blank the very count and merged note its dialog asks about.
- **A status or merge answer that lands after a stage has begun is dropped.**
- **A second create at a path being made is refused**, as is one at a path whose
  failed stage waits for its Dismiss. git makes one of the two at most, and the
  path has one row, which can show the steps and Cancel of one.
- **A path already listed is not claimed at all**, or a create git is bound to
  refuse would blank someone's row for the length of its pre-create hook.
- **The sheet's Cancel stops its own create alone**, never one from the command
  line, and from the first wait on: a slow host's answer about the project's
  file comes before any path is claimed. From then on, one pressed while the
  host has gone quiet takes effect once its link is found dead, and says nothing
  unless git had been asked to add it.
- **git's `initializing` mark is read whatever its language.** git writes that
  lock's reason in the user's language, so a lock also counts where the checkout
  has no index yet and the lock is no newer than the record's `gitdir`, as only
  the add writes it first. A checkout holding nothing but `.git` is not counted,
  as that is `add --lock --no-checkout`. Cost: a user's own lock whose reason is
  exactly `initializing` holds the badge back, and an add is counted finished
  for the moment before its first file lands.
- **A lock over ten minutes old is an add that died.** git clears it only on a
  signal it can catch, so after a SIGKILL or a power cut the row would have no
  badge for good. Cost: a checkout slower than that is counted partway.
- **A project wearing git's mark is listed again each minute**, as nothing on
  disk changes when a lock grows old. Cost: one `git worktree list` a minute
  while an add runs.

## Reviewed and left as is

- **Each keystroke in the branch field rebuilds the "Based on" picker over every
  branch.** Unmeasured; settling it needs a run against a repository with
  thousands of remote branches.
