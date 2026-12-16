# Watching and status reads

The watcher, the poll, which rows are read when, the pace, and the git reads
that write nothing. Newest at the bottom.

- **The host's daemon watches and reads; the app only says what to watch.** It
  sends the projects of that host, their worktrees, which rows are wanted, the
  counting setting, whether a window is in front, Settings included, and whether
  the one on screen shows a worktree's files, again whenever one changes. The
  daemon answers with events: a row's status, a project's default branch and
  last commits, its merge verdicts, its folder going or coming back, and its
  worktree list changing. So a remote host (step 8) reads its own worktrees, and
  only counts cross the wire.
- **A status event is sent only when the status changed**, or the marks the
  Files panel lists by (files/panel.md), which the app keeps apart, so a burst
  of writes that leaves the counts alone redraws nothing.
- **A run with no window in front, a screenshot or a scripted run, reads as
  frontmost**, or its rows would wait for the sixty-second round.
- **Each project's parent folder is watched one level deep**, so a project's
  folder going or coming back shows at once. It was checked at launch and on
  add only.

- **Status is polled frontmost only, and for rows in view**: a collapsed
  project's worktrees wait until it opens, bar the main one, whose branch
  catches a checkout, the selected one, any the sidebar filter shows and any on
  the board. While the filter has text it decides alone, so an open project's
  hidden rows wait too. Opening a project reads its rows alone; reading every
  project's let a few clicks run full rounds beside the poll's. A change to the
  filter's text reads a quarter second after typing stops, or the rows it brings
  back showed what they had when hidden until the next tick.
- **The filter reads only the rows it brings back**, those not polled through
  every keystroke since the pause before: it ran a full round at each pause.
- **A row being read is not read again beside it.** Opening a project or
  filtering re-read rows the poll was already reading. A removal's read and
  `worktrees show` are the exceptions, each having to start after what asked for
  it. Cost: `worktrees show` runs git every call, past the pace, so a script
  polling it on a slow repository reads as often as it asks.
- **A read beside another counts only for rows no later read has answered.** A
  poll landing after a removal's forced read wrote its older, cleaner counts
  over the newer ones the dialog was built from. Dropping it for a later read
  merely begun, or one whose git failed, left the dialog reading "changes
  unread".
- **So is an older read of `.multishell.json`**: a list refresh reads it before
  awaiting git, and landing after a tick's newer read put the old settings back,
  a trust question about bytes gone included.
- **What git says it ignores, asked across a rule change, is not kept**: it put
  back the verdicts the change had just forgotten, and edits under a folder no
  longer ignored read no status until the next round.
- **An older worktree list landing after a newer one is dropped.** It discarded
  a worktree the newer list held, with its tabs and shells. A list that failed
  is no newer list, so it takes no place: it held off an older one that worked.
- **A change seen during that read is read again once it lands**, when the pace
  allows. Dropped, a command finishing mid-read left the badge on what git saw
  before it until the next read due, ten times a slow read.
- **The app's git reads write nothing**, and the status read forbids optional
  locks, or it takes the index lock and fails the user's own commit. A read that
  wrote under a watched folder would fire the watcher into reading again.
- **The worktree list is read NUL-terminated.** git's own documentation calls
  the plain form unsafe for a path holding a newline, whose second half read as
  another attribute, so the row carried a directory that does not exist.
- **A watcher tick checks the worktree records only for the project whose common
  `.git` fired.** Every tick used to re-read every project's records and re-arm
  every watch, for a comparison that almost always came out equal.
- **Every project's records are compared at each round in front and on a return
  to the front**: another machine adding, removing or locking a worktree on a
  share raises no event here, so its row waited for a Refresh.
- **Where git keeps refs in reftable, the records include each stack's
  `tables.list`**: every `HEAD` file there reads `.invalid`, so a branch switch
  changed no record and the sidebar kept the old branch. Any ref write changes
  the list, so such a repository lists its worktrees on every commit.
- **Watches are re-armed wherever a list changes what is watched**, whichever
  read listed it: re-armed only after a records check, a worktree the branch
  check listed first was never watched.
- **The watcher resolves its directories on a blocking thread**: a repository on
  a stalled mount would hold the daemon's watch until the mount timed out.
- **A slow `git status` is asked for less often.** On a monorepo one read every
  few seconds kept the disk busy for as long as the app was in front.
- **The pace is a multiple of how long the last read took**, so the disk spends
  a small fraction of its time on a badge and a quick read is unaffected. The
  badge is shown stale for that long rather than hidden.
- **A change in the worktree reads a quarter second later where the pace has
  nothing against it**; the same rule holds a slow one back, where bursts of
  changes would otherwise arm that read constantly.
- **Only a read that badged a row is remembered.** One thrown away because its
  worktree went would pace the next read out, which is the stale badge the pace
  exists to avoid.
- **Adaptive rather than a per-project toggle**, so a small repository beside a
  large one loses nothing and nobody has to find a setting.
- **A single row's status read checks the branch as the round does.** It dropped
  the branch it had just read, so a checkout in the main worktree kept the old
  name until the next round.
- **FSEvents watches every worktree folder and each project's common `.git`,
  recursively**, replacing a kqueue watch of git's worktree records and a
  five-second status poll. Edits, a checkout, a commit, a stash and a fetch show
  in about half a second: 150 ms for FSEvents to gather a burst, 250 ms for the
  burst to settle, then git.
- **One stream for everything on macOS, so no folder needs a descriptor.**
  kqueue fires only for a directory's direct children, and a descriptor per
  folder of a source tree would run out of the 256 a GUI app is given. Linux
  has only inotify, one watch per directory. Cost: a tree past the kernel's
  `max_user_watches` goes partly unwatched, its edits waiting for the round.
- **A change is reported within the deepest watched directory**, so a change in
  `.git` belongs to the git directory and not the worktree around it, and as the
  directory holding it, deep enough to ask git whether it is ignored.
- **A change in `.git` reads every row of that project and its branch scan**: a
  ref, the index, `HEAD` or `packed-refs` can move any row's branch, arrows or
  landed badge.
- **Only `HEAD`, `index`, `refs`, `packed-refs`, `reftable`, `config`, `info`,
  `worktrees`, `modules` and `config.worktree` count**, and no `.lock` anywhere
  under `.git`. The rest is a command's scratch: `objects` and `logs` change
  beside a ref that says the same, `FETCH_HEAD` is all a fetch that finds
  nothing writes, and an editor's auto-fetch re-read every row every few minutes
  for it. A fetch that brings a commit moves a ref and still reads.
- **The stream reports files, not directories**, since `FETCH_HEAD` and `HEAD`
  share one. A `.lock` keeps its whole path where every other change is folded
  to its directory: a fetch that finds nothing locks each remote ref and lets
  go, which folded into `refs/remotes` read as the ref moving. A `.gitignore`
  keeps its whole path too, so a nested one changing is seen.
- **A change under a git directory reaches routing whole**, and a linked
  worktree's own `worktrees/<name>/` is judged by the entry inside it: a fetch
  run there writes its `FETCH_HEAD` in that folder, and folded to the folder it
  read as the worktree's `HEAD` moving.
- **Routing standardizes each path once.** Comparing URLs restandardized both
  sides of every pair: 5,000 directories against 10 projects of 3 worktrees took
  0.71 s of the main actor in a debug build, 0.18 s once each was kept. The
  match is built once a batch and again only where the awaits between changed
  the rows.
- **A change in a worktree's files reads that worktree alone**, the deepest one
  holding it, since linked worktrees can sit inside the main one.
- **A burst is never pushed back by the next change**: the read runs a quarter
  second after the first, or a build writing continuously would hold the badge
  for its whole length. No status read is closer than a second to the last, and
  a read the pace holds back waits until it is due rather than being dropped.
- **A return to the front reads everything**, and a row the pace holds back then
  is read once it allows. Without that, a change made in the background waited
  for the backstop. git's records are still compared in the background, a new
  worktree being a row.
- **Terminal output, a retitle and a finished command read no git now.** The
  file event covers each, and a spinner's retitles or a streaming log armed a
  read for nothing.
- **A sixty-second poll stays as the backstop**, for what no event reports, such
  as an add's lock growing old. A dropped batch counts as a change to everything
  watched, as does one FSEvents coalesced at a folder for its whole subtree.
- **A worktree on a volume that is not local is read every five seconds too**,
  as every worktree was before: FSEvents reports only what this Mac writes to a
  share, not what another machine does.
- **The line count against `HEAD` is `diff-index`, not `diff`.** `diff HEAD`
  writes refreshed stat data into a new index whenever a tracked file was only
  touched, `--no-optional-locks` or not, and the watcher read the app's own
  write as a change. `diff-index` counts the same at the same cost and writes
  nothing; a file only touched is left out of its `--numstat`.
- **No git command the app runs by itself may write under `.git`.** A write
  there is a change event, and the event schedules the read that wrote it again,
  once a second for as long as the app is in front.
  `everyReadTheAppRunsByItselfLeavesGitsDirectoryAsItWas` compares `.git` around
  each such read, and a new read joins it. `ls-tree`, which an All changes tab
  runs on its events, has not yet.
- **git's file monitor is the exception git makes for us**: with
  `core.fsmonitor` on, every query writes a cookie under the git directory it
  ran in, `fsmonitor--daemon/` in a repository's, a linked worktree's, a
  submodule's or an embedded repository's own git directory. A path through any
  of them calls for no read, and the watcher keeps those names whole, or the
  directory and socket a monitor makes as the app's read starts it would read as
  their parent, once per start. Turning the monitor off for the app's reads
  would end the write but cost the speed-up on the large repositories that turn
  it on.
- **What writes does so once, on a request**: add, remove, prune, a branch
  delete, Fetch, the push before a new pull request, and a merge or rebase from
  the base or its Abort, each followed by one round of reads that write nothing.
  The one write the app makes unasked is the index refresh a second after a
  create, once per worktree.
- **Git moving in a repository embedded in a worktree names that repository's
  folder as changed**, so the tabs on its files, read against its own `HEAD`,
  read again. A submodule's git directory is the outer repository's, so its
  moves re-read every open file.
- **A change in a git directory inside another's is the inner project's.** A
  submodule added as a project keeps its git directory under the outer one's
  `modules/`, and the first match a dictionary yielded picked between them.
- **A change belongs to the deeper of the git directory and the worktree holding
  it**: `.git` sits in the main worktree, and a bare repository's worktrees can
  sit in its git directory, whose edits were read as git's scratch and dropped.
- **A re-arm keeps the stream it replaces delivering until `stop`.** The new
  stream starts after its paths resolve and reports nothing from before, so a
  change in that window lived only in the old stream's batch, which was being
  dropped. A change reported twice costs a coalesced read.
- **A folder wanted both with its subfolders and without is watched with
  them.** Each project's parent is watched one level deep, and the watcher keeps
  only its last call for a path, on macOS and Linux alike: with a project inside
  another's folder, the outer one's deep edits waited for the round, at some
  launches and not others.
- **A re-arm overtaken while it awaited arms nothing**: landing last with the
  older list, it left a new worktree unwatched until the next re-arm.
- **A queued read waits again if the pace moved while it slept.** A forced read
  begun before the change and landing in that wait moved it on, and the read it
  then refused was the change's own.
- **Opening the board reads the rows only it shows**, as opening a project does:
  a worktree in a collapsed project with a live shell went unread while hidden,
  and the card wore that until the round.
- **Cost: a change to the user's own git config or global excludes file waits
  for the sixty-second round.** Both sit outside every repository, and watching
  `~/.gitconfig`'s directory would be watching the home folder.
- **A change only under directories git ignores reads no status**: `npm install`
  filling `node_modules`, or a dev server writing its build, read the row once a
  second for as long as it wrote. `git check-ignore` is asked once per directory
  and the answers are kept. Cost: an ignored file beside tracked ones below the
  worktree's top, `src/debug.log` or a nested `.DS_Store`, still reads, changes
  there being reported by the directory holding them.
- **The watcher still reports those changes**, filtered only where a status read
  is decided: the Files panel and a file tab show an ignored file change. Cost:
  an install's events still reach the main actor, a dictionary lookup per
  directory once git has answered.
- **A directory holding a tracked file is not ignored**, as git says, however
  deep the file, so a force-added file under `node_modules` still reads. Any
  change to the project's git state forgets its worktrees' answers, since
  `info/exclude` or a file forced into the index changes what git ignores. A
  return to the front and the round forget them all, the global excludes file
  raising no event.
- **An answer is kept only for a path that exists.** git matches `node_modules/`
  against nothing while the directory is gone, as between `npm ci` removing it
  and the install, and that answer kept read the whole install. A negated
  `!/gen/` goes wrong the other way, reading ignored.
- **The Files panel's worktree is read on its events while the window shows**,
  front or not, so coming back never shows a stale list (files/panel.md). A
  worktree whose All changes tab is shown is read the same way, and so is the
  Search page's, its search following the same reads. Coming on screen behind
  another app reads it at once. Other rows keep the frontmost-only reads.
- **A new project's branches and a newly chosen default branch are looked for at
  once, whatever is in front**: what asked is the user, not a file.
- **Adding a project, or Refresh on one, reads its badges and branches at
  once.** Its rows' files were written before the watcher armed, so no event
  brings them, and the round is a minute off: an added project showed no badge
  for up to a minute.
- **`check-ignore` is handed each path as `./<path>`** and its answers mapped
  back: it reads pathspec magic after `--` and refuses `--literal-pathspecs`, so
  one file named `:!notes` failed the batch. That file read unreadable, every
  All changes file fell back to reading alone (0.08 s became 3.3 s for 300), and
  every event read status.

## Reviewed and left as is

Raised by reviews and settled; a review need not raise these again.

- **A repository's own fsmonitor command and filter drivers run on the poll**
  (bug hunt, 2026-11-26): a `core.fsmonitor` command runs on every index read,
  and `filter.<name>.clean` with a `.gitattributes` line on `status`,
  `diff-index` and the patch reads once a file's stat goes stale. Owner's
  choice: the repository's own config is trusted, as running git in that folder
  does the same. Blanking repo-local filters broke git-crypt and
  `git lfs install --local`, whose files then read as modified.
