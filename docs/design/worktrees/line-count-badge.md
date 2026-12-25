# Line-count badge

The badge on a worktree's row: lines added and deleted, files that changed with
no line to count, and the arrows for commits to push and pull.

- **The badge counts lines, and only for a dirty worktree.** A dot and a file
  count would say something had changed and nothing about how much.
- **Both line counts are drawn whenever the worktree is dirty**, zeroes
  included. A badge that changes shape as the index fills reads as broken.
- **A badge out of room drops its file count, then its arrows**; the tooltip
  names both. The name truncates first. `+12345 −6789 ~12 ↑3 ↓2` needs 229.5 pt,
  and a row at the narrowest sidebar has 164.
- **A count of five digits or more is grouped** by the user's own separator,
  `+16,621`, as `+16621` is hard to read; four digits stay plain.

## The arrows

- **A branch with no upstream counts ↑ against the project's default branch**,
  or one never pushed would show no arrow however many commits it held. A commit
  any remote-tracking ref holds is left out, as in a branch pushed without `-u`.
  Cost: one `rev-list` a read for such a branch.
- **A checkout of a local default branch and a branch with no commit yet count
  none.** A local `main` with no upstream beside `origin/main` does count: its
  commits are unpushed.
- **A failed count fails the read**, which keeps the last badge, rather than
  reading as nothing ahead.
- **Those branches are read again when the default branch resolves or changes
  name**, as launch reads statuses before the first branch scan.

## What is counted

- **Staged and unstaged lines come from one diff against `HEAD`**, with the diff
  of the index alone wherever that one fails. Before the first commit it counts
  from the empty tree. Only a branch git says has no commit gets that, or a
  failed read would badge the whole checkout as added.
- **An untracked file has no diff at all**, so its lines are counted by reading
  it. Without that a deleted file's lines would count and a new file's would
  not, which is the shape of most branches early on.
- **Only the first 500 new files are read**, each up to 1 MB and 8 MB in all, so
  with more than that the lines are a floor. Every new file still counts as a
  changed file. The limits are checked against a file's size before it is read,
  so a small file after one that would not fit is still counted.
- **A symlink, a file too big and a binary file count as files with no lines.**
  Reading through a link into a huge file would take the whole limit.
- **A new file's line count is kept by its path, size and date**, so an
  unchanged tree is not read again: 500 files of 16 KB took 51 ms a poll. A file
  that could not be read is not kept, as fixing its permission leaves its date
  alone.
- **New files are read off the daemon's async threads**, which are as many as
  the cores: in a probe, 64 blocking reads made an unrelated task wait 5.15 s
  for a thread. Cost: a dead mount holds a thread per read.
- **New files are not read through a memory map.** One another process truncates
  meanwhile would raise a signal, not an error the code can catch.
- **Every count comes from one list of changed files**: the badge, its tooltip,
  the removal dialog, `worktrees show` and the Files panel. Two reads would
  count a new folder as one entry in one place and as every file in another.
- **New files are listed with `ls-files --others`, not
  `status --untracked-files=all`.** Status by itself shows a new folder as one
  entry. Asked for all, it loses git's untracked cache, 294 ms on a large clean
  tree against 115 ms.
- **That list runs only where status found an untracked file.** Where it fails
  the folder stays one entry, so the tree never reads as clean.
- **A binary file and a mode change have no line for either column**, and a zero
  badge on a plainly changed worktree reads as broken, so they are counted as
  files instead.
- **A conflicted path is not one of those**: the diff prints zeroes for it, and
  the tooltip already says it is conflicted.
- **Nor is a row whose counts are neither numbers nor both dashes**, which is
  not output git produces.

## The settings

- **Staged and unstaged is the default**, since an index empty through most of a
  change gives a badge that reads zero.
- **Staged Only counts the index alone and no untracked file**: what a reviewer
  is about to see rather than what the tree holds. The Changes list, its footer
  and All changes list the same files under Modified.
- **Cost: two or three git calls a dirty worktree.** Which kind of change a
  worktree holds is only in the tooltip; for one file, a file tab's dot and
  gutter say it.
- **Changing the setting starts every read afresh**, and one already in flight
  is dropped, as it counted what the badge no longer means.
- **The counts fix rename handling and the diff algorithm**, so two people with
  the same app settings see the same numbers whatever their git config: a
  personal `diff.algorithm=histogram` can turn +1 −6 into +8 −13. A move is a
  file gone and a file added.
- **The algorithm is a global setting, Histogram by default** where git's own is
  Myers. It is about the person reading the badge, not the repository, so no
  project overrides it.

## Reviewed and left as is

Raised by reviews and settled; a review need not raise these again.

- **A `[gone]` upstream counts no ↑ past the base.** After a squash merge every
  commit on the branch is past the base and on no remote, so each landed branch
  would wear ↑N for work that was pushed and merged.
- **A branch tracking a local branch counts ↑ against it, as git does.**
  `git status` names a local upstream as it names a remote one; telling them
  apart costs a config read on every status read.
- **A repository with no remote shows ↑ past its local trunk.** ↑ counts commits
  beyond the base that were never pushed, and with no remote none were.
- **A merged badge on a branch with no upstream stays up through a new commit
  until the verdict is asked again.** The commit moves a ref, whose scan asks
  again on its own budget.
- **A branch pushed without `-u` whose remote branch was deleted after a squash
  merge shows ↑N.** With no upstream and no remote ref left, git holds nothing
  that tells it from a branch never pushed.
- **The control reply's `ahead` carries the badge's count, with no upstream
  field.** The record is what the row's badge and tooltip read.
- **The unpushed count runs on every status read, not cached on the refs.**
  `rev-list --count HEAD --not <base> --remotes` took 10 ms with 5,100 packed
  remote refs, beside a read that already runs `status` and a diff.
- **The count is in the status read rather than the branch scan.** `ahead` stays
  one field that the badge, tooltip, merged badge and control reply all read;
  counting in the scan would split it across two reads.
- **Launch reads a never-pushed row twice**, before and after its base resolves.
  Scanning branches before the first status reads would hold every badge back
  behind a `for-each-ref` per project.

### Asked both ways

Reviews have asked for each of these and for its opposite. The side below is the
one kept; a review that would argue the other side need not raise it.

- **The unpushed count runs before the diffs, not beside them.**
  `STATUS_READ_WIDTH` limits how many git processes run at once, so each read
  keeps to one at a time, and the count takes about 10 ms.
