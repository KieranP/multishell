# Modified and Branch

What the Changes list and a file tab count from, and why each went the way it
did.

- **Branch counts from where the branch left its project's base branch**,
  committed or not, new files whole: once an agent commits, Modified empties
  while Branch still shows its work. The base is the merged badge's
  (merged-branch.md); the count is `diff-index` against
  `git merge-base HEAD <base>`, the working tree included and the base by its
  full ref, as a tag of its short name would be counted from instead.
- **Modified or Branch is one choice for the Changes list, every file tab and
  the All changes tab**, so a tab never counts from somewhere other than the
  list it was opened from. The Files page counts against `HEAD` whatever it
  says.
- **Branch is read again after each status read of the panel's worktree that
  finds a file changed or the base moved**, even where no count moved
  (files/panel.md): an edit back to the base's text leaves the count against
  `HEAD` as it was, and under Staged Only an edit on disk moves no status at
  all. Each read waits ten times what the last cost, a second at least, so a
  busy checkout's take at most a tenth of a core. Only the panel's worktree and
  one whose All changes tab is shown are read (files/all-changes-tab.md), and
  the result is forgotten on leaving Branch, so coming back draws none as
  current.
- **A tab's diff is two, from the commit to the index and from the index to the
  disk.** Where either is empty the other is the whole change; only where both
  hold something is git asked from the commit to the disk. That one run took
  Apple's git 2.54 1.35 s for any file in the index's first folder, in a
  checkout of 60,000 files, and 10 ms for one further on. Homebrew's 2.98 takes
  10 ms for either. Cost: a file staged and then edited takes a third run.
- **A Branch read that fails keeps the last**, an unborn `HEAD` being the one
  failure that is a verdict, no shared history. A merge base past a shallow
  clone's cut is a failure too, git not holding the commits to say, and so is a
  diff over a blob git cannot read, which listed nothing changed.
- **Under Modified the paths are those `git status` names**, as the badge's are,
  and a diff gives only their lines. A file staged then put back on disk is
  listed with no lines, and one staged new then deleted as deleted. Where git
  cannot make that diff a `--cached` one counts, or none does: status compares
  ids and dates, so it answers where the contents are gone. It is asked for new
  files too, or it would pass over a submodule holding only those. Cost: a walk
  for those, and a second of the tracked files where one has changed.
- **Under Branch, one `diff-index --raw --numstat` pass, numstat saying which
  paths changed and the raw record only how**: against a commit, a file whose
  stat alone moved gets a raw record and no count, unless it is binary, which is
  listed until git next refreshes its index.
- **No base branch, no Branch**: the list is empty and a file tab offers no
  switch, counting from `HEAD`; a branch with no shared history or no commit yet
  counts from `HEAD` under either, the footer saying both that and how many
  files changed since. Cost: a project no scan has answered for, missing or
  failing, lists nothing under Branch and says nothing.
- **A tab under Branch marks nothing staged**, the index holding the branch's
  commits too. On the base itself the merge base is `HEAD` and the marks are
  exact, so they stay. Before its project's first scan a tab under Branch counts
  from `HEAD`, as waiting would leave it blank where a scan never answers. A
  submodule's file counts from the submodule's `HEAD` but keeps the switch,
  which is the one choice and so still moves the list and the other tabs. Cost:
  a file the branch deleted lists under Branch but does not open, the open rule
  reading only the index's and `HEAD`'s copies.
- **Each read of a tab under Branch asks `git merge-base` afresh**, about 8 ms
  on Ghostty's 18,000 commits, rather than keeping one that a commit, a checkout
  or a fetch would each make stale. The tab's pace counts it.
- **A base that moves reads every tab in its project again under Branch**, as it
  may move the merge base: fetching is the user's, so that is rare.
- **A tab counts its anchors and saved scroll by the committed side**, the merge
  base's text under Branch, so a new scope moves them as a commit does.
- **A tab's dot is its own read's under either scope**, so a binary file has
  one, and the panel may be on another tab or closed.
- **A click on a sidebar row's git badge sets Modified for every tab too**, the
  scope being one choice. Cost: someone reading under Branch is taken off it.
- **Costs left under Branch**:
  - A merge base git cannot read leaves a tab its last rows of text, which may
    be the other scope's after a switch. A tab with none says git could not say,
    rather than count from `HEAD` unseen.
  - A Branch read that fails with none before it leaves the list blank.
  - With a local `main` as the base, each commit to it reads every tab in the
    project again at once, as a fetch does for a remote one.
  - Each tab read asks `rev-parse HEAD` beside `merge-base`.
  - A Branch tab's saved scroll is numbered by the merge base. If the first read
    after a relaunch comes before its project's scan, it lands by `HEAD`'s
    numbering.
  - A worktree whose status read keeps failing reads no Branch either, its new
    files coming from that read.
