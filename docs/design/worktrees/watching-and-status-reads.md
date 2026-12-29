# Watching and status reads

A "round" below is the read of everything once a minute.

## What is watched

- **The host's daemon watches and reads; the app only says what to watch.** So a
  remote host reads its own worktrees, and only what changed crosses the wire.
- **Every worktree folder and each project's common `.git` is watched, with all
  its subfolders**, so edits, a checkout, a commit, a stash and a fetch show in
  about half a second.
- **A project's folder going or coming back shows at once.** On Linux its parent
  is watched one level deep. On macOS its own path is, there or not, as a stream
  takes in all below what it is over: with the parent in it, 8 processes writing
  beside a project lost it changes 171 times in 5 seconds, each a read of
  everything, and none without.
- **On macOS one FSEvents stream covers everything**, and holds no folder open.
  kqueue sees only a folder's direct children, and a descriptor per folder of a
  source tree would run out of the 256 a GUI app is given. The stream is made
  again over every folder each time the set changes, so a set goes in whole:
  folder by folder, a project of 150 worktrees costs the square of their number.
- **The stream does not ask to be told of a watched folder's root moving**, as
  FSEvents then opens every folder on the way to each: 600 for 40 worktrees. A
  watched folder that is itself moved, removed or made again is still reported.
  Cost: one above it that is renamed is not, and waits for the five-second look
  at the projects' folders or the round.
- **FSEvents starts no stream over 4,096 folders.** The log says so, and every
  change waits for the round until the set is smaller.
- **Linux has only inotify, one watch per directory.** Cost: a tree past the
  kernel's `max_user_watches` goes partly unwatched, its edits waiting for the
  round.
- **On Linux a watch ends with its folder**, and one made again in the same
  place has none, as when a script removes a worktree and adds it back at once.
  A worktree whose own folder changed, or was missing, is watched afresh at its
  project's next git change, which `git worktree add` always makes, or at the
  round.
- **A mount that has stopped answering holds up its own project alone.** Every
  look at a project's folder and git directory is asked on a thread of its own,
  one at a time per project, and that project's reads wait for it: git started
  on such a mount never ends, and would keep a place every project reads with.
  Cost: a mount that dies while its rows are being read keeps those places until
  it answers.
- **What is watched is brought up to date wherever a list changes it.** The old
  watch keeps reporting until the new one is up, or a change in between would be
  lost. On macOS the new stream goes on from the last event the old one
  reported. A change reported twice costs one read.

## What counts as a change

- **A change belongs to the deepest worktree or git directory holding it.** A
  `.git` is in the main worktree, a submodule's git directory is under the outer
  repository's `modules/`, and a bare repository's worktrees can be in its git
  directory.
- **A change in `.git` reads every row of that project and its branches**: a
  ref, the index, `HEAD` or `packed-refs` can move any row's branch, arrows or
  merged badge.
- **Only the entries of `.git` that hold state count**, and no `.lock`: the rest
  is a command's scratch. `FETCH_HEAD` is all a fetch that finds nothing writes,
  and an editor fetches every few minutes. A fetch that brings a commit moves a
  ref and is read.
- **Git moving in a repository inside a worktree reads again the tabs on its
  files**, as they are drawn against its own `HEAD`. A submodule's git directory
  is the outer repository's, so its moves read every open file again.

## Which rows are read, and when

- **A change in a worktree's files reads that worktree alone**, a quarter second
  after the first change. The next change does not push the read back, or a
  build writing continuously would hold the badge for its whole length.
- **Status is read only with a window in front, and only for rows that show.** A
  collapsed project's worktrees wait until it opens. The exceptions are its main
  worktree, whose branch must catch a checkout, the selected worktree, and any
  with a card on the board, which a saved tab whose shell has not started yet
  has not.
- **Opening a project or the board reads only the rows that brings into view**,
  as a few clicks would otherwise each run a full round.
- **While the filter has text it alone decides which rows are read**, a quarter
  second after typing stops, and then only the rows it brought back.
- **A run with no window in front, a screenshot or a scripted run, reads as if
  in front**, or its rows would wait for the round.
- **A row being read is not read again beside it**, except for a removal, a
  project's Refresh and `worktrees show`, which each need a read begun after
  they asked. Cost: `worktrees show` runs git every call, so a script polling it
  on a slow repository reads as often as it asks.
- **A new row is read once the watcher is over it**, or after five seconds and
  again once it is: a change between the read and the watch would raise no
  event.
- **Reads due as another app comes in front are dropped**, and a return to the
  front reads everything. The list of worktrees is still kept up in the
  background, as a new worktree is a row.
- **Changing what a badge counts recounts the ones shown at once**, behind
  another app too, as `multishell` can change it from a terminal there.
- **A worktree made behind another app has its project's branches scanned**, or
  its row would show no merge state until the return.
- **A scan the default branch setting changed under is dropped** and another
  starts at once, or the rows would count against the setting left behind.
- **Terminal output, a retitle and a finished command read no git**, as the file
  events cover what they change, and a spinner retitles constantly.
- **The round stays as the backstop**, for what no event reports, such as an
  add's lock growing old. Events the system dropped count as a change to
  everything watched.
- **A worktree on a volume that is not local is also read every five seconds**,
  as the watcher hears only what this machine writes to a share.
- **The worktree the Files panel shows is read on its events while its window
  can be seen**, in front or not, so coming back never shows a stale list
  (files/panel.md). So are those whose All changes tab or Search page is shown.
- **Adding a project, Refresh on one, or choosing its default branch reads at
  once**, whatever is in front, as the user asked. Its files were written before
  the watch began, so no event brings them.
- **Statuses that land within 100 ms of one another draw once.** Each redraws
  the window and builds the board again, and a project may have 150 worktrees.
  The first is shown at once, and any other event takes those waiting with it.
  Cost: a badge after the first is up to 100 ms later.

## Which answer stands

- **A status is sent only when it changed**, so a burst of writes that leaves
  the counts alone redraws nothing.
- **An older read landing after a newer one that succeeded is dropped**, whether
  of a row's status, of `.multishell.json` or of the worktree list. An older
  list could discard a new worktree with its tabs and shells, and an older
  status could empty the count a removal's dialog is built from. A newer read
  that failed drops nothing.
- **What git said it ignores is not kept across a change of the rules**, or
  edits under a folder no longer ignored would be read only at the next round.
- **A change seen during a read is read again once it lands**, when the pace
  allows.
- **Any status read that finds another branch has the row take it**, so a
  checkout shows without waiting for the list.

## The worktree records

- **The worktree list is read NUL-terminated**, as the plain form is unsafe for
  a path holding a newline: the row would carry a directory that does not exist.
- **A change checks the worktree records only for the project whose `.git`
  fired.** Every project's are compared at each round in front and on a return
  to the front, as another machine adding, removing or locking a worktree on a
  share raises no event here.
- **Where git keeps refs in reftable, any ref write lists the worktrees again**:
  every `HEAD` file there reads `.invalid`, so a branch switch shows only in the
  refs' own files. Cost: such a repository lists its worktrees on every commit.

## The pace

- **No status read is closer than a second to the last, nor than ten times what
  the last one took.** The disk so spends a small part of its time on a badge
  even in a monorepo, and a quick read is unaffected. A read held back waits
  until it is due rather than being dropped. Cost: the badge is stale for that
  long.
- **Adaptive rather than a per-project switch**, so a small repository beside a
  large one loses nothing and nobody has to find a setting.
- **Time asleep counts towards the pace**, or a slow row's badge would stay
  stale for minutes after the machine woke. Such a read starts within five
  seconds.
- **Only a read that badged a row sets the pace.** One thrown away because its
  worktree went would otherwise hold the next read back.
- **One status read runs per worktree at a time, eight at most across the
  watch**, and changes seen meanwhile wait for the next. A check per batch of
  events once ran 1,500 at once while several worktrees were deleted, and the
  descriptors they held made `git worktree remove` fail.

## Ignored directories

- **A change only under directories git ignores reads no status**, or
  `npm install` or a dev server's build would read the row once a second for as
  long as it wrote. `git check-ignore` is asked once per directory and the
  answers are kept. Cost: an ignored file beside tracked ones below the
  worktree's top, such as `src/debug.log` or a nested `.DS_Store`, still reads,
  as changes there are reported by the directory holding them.
- **A file tab and an open ignored folder on the Files page still follow an
  ignored file's change**, as only the status read is held back.
- **A directory holding a tracked file is not ignored**, as git says, however
  deep the file.
- **The answers are forgotten when they may be stale.** Any change to the
  project's git state forgets its worktrees', since `info/exclude` or a file
  forced into the index changes what git ignores. A return to the front and the
  round forget them all.
- **An answer is kept only for a path that exists.** git matches `node_modules/`
  against nothing while the directory is gone, as between `npm ci` removing it
  and the install, and that answer would read the whole install.
- **`check-ignore` is handed each path as `./<path>`**: it reads pathspec magic
  after `--`, so one file named `:!notes` would fail the whole batch.
- **A change to the user's own git config or global excludes file waits for the
  round.** Both sit outside every repository, and watching `~/.gitconfig`'s
  directory would be watching the home folder.

## What git writes

- **No git command the app runs by itself may write under `.git`.** A write
  there is a change, which would schedule the read that wrote it again, once a
  second for as long as the app is in front.
- **The status read forbids optional locks**, or it would take the index lock
  and fail the user's own commit.
- **The line count against `HEAD` is `diff-index`, not `diff`.** `diff HEAD`
  writes a new index whenever a tracked file was only touched,
  `--no-optional-locks` or not. `diff-index` counts the same at the same cost
  and writes nothing.
- **git's file monitor is the exception.** With `core.fsmonitor` on, every query
  writes a cookie in `fsmonitor--daemon/` under a git directory, so a change
  there calls for no read. Turning the monitor off for the app's reads would end
  the write but cost the speed-up on the large repositories that turn it on.
- **The one write the app makes unasked is the index refresh after a create**,
  once per worktree (creating.md).

## Reviewed and left as is

Raised by reviews and settled; a review need not raise these again.

- **A repository's own fsmonitor command and filter drivers run on the poll**: a
  `core.fsmonitor` command runs on every index read, and `filter.<name>.clean`
  with a `.gitattributes` line on `status`, `diff-index` and the patch reads
  once a file's date goes stale. The repository's own config is trusted, as
  running git in that folder does the same. Blanking repository-local filters
  would break git-crypt and `git lfs install --local`, whose files would read as
  modified.
