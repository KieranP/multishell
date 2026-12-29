# The All changes tab

One scrolling diff of every change in a worktree: what it does and why, with
what it leaves out under Costs. The owner's picks are from the mockups of
2026-11-14 (issue #42).

- **The exception to "no diff tab"** (files/file-tabs.md). Reviewing what an
  agent did across twenty files meant twenty tabs stepped through one by one.
  This tab is that review; the file tab stays as it was.
- **A third tab kind, not a file tab holding many paths.** A file tab's path,
  title, strike and dot each assume one file, and a kind of its own makes every
  match on the kind say what this tab does.
- **At most one a worktree**, never leaving it, since it is that worktree's
  review.
- **Saved under a key of its own, read lossily**, so an older build drops it as
  it drops file tabs.
- **A click on a Changes row shows this tab at that file** (owner's ask) rather
  than the file's tab; the Files page and Search still open the file's tab.
- **A clicked Changes row stays lit until the reader scrolls**, though the row
  of the file at the top is the one lit otherwise: a file near the end cannot
  reach the top, and the click seemed to do nothing (owner's report).
- **The files are the Changes list's, in its order**, so a submodule or a nested
  repository is left out here as there.
- **One pace counts the list and the changed files' reads together**: read as
  each change was told, a file an agent kept writing was read back to back,
  twice a save.
- **A new scope, base or algorithm throws away the list under way and every read
  begun under the old one.** A read kept from the old scope moved review
  comments to the wrong lines.
- **Each file is read by the file tab's reader, order and highlighter**, so a
  file reads and colours the same in both.
- **Only the files near the screen are read** (owner's ask). One that changes
  while away from the screen keeps its old rows until the list nears it and its
  new read lands: dropped at once, a commit would empty the tab. The file a
  comment is being written on is read wherever it is, as Add checks the lines
  quoted against it.
- **A file shows a notice and Open File in place of its rows where the files
  before it in the list hold 200,000**, and is read again once they hold fewer.
  One file past that by itself still shows. Counted over every file, a read of
  the first again put its own rows away for those of the files after it.
- **GPUI's variable-height list draws it**, so a header, its rows and its folds
  lay out alike and only what is on screen is drawn.
- **Three lines of context around each change, as `git diff` keeps.** An
  unchanged run shorter than four lines shows whole, its fold row saving little.
- **Opened folds are kept for the run by the file on disk's line numbers**, so a
  re-read keeps them, and opening one of the two folds a comment left leaves the
  other shut.
- **A header's chevron collapses its file for the run only**, as the owner did
  not need it kept across launches. The bar's menu collapses or expands every
  file (owner's ask).
- **The header of the file at the top is held over its rows** once its own has
  scrolled past (owner's report). While the next header pushes it up it takes no
  clicks: it reaches under the bar, where a click on Split would also open the
  file.
- **The change letter's square is the selection's colour where a theme's fill is
  opaque**, as an opaque fill drawn twice reads as none.
- **The bar's step buttons go across files**, and a file still to be read is a
  stop at its header (owner's pick): it is then read, and the next step goes
  into its changes.
- **A step to a review card moves the list again after the frame that draws the
  card**, whose height is known only then.
- **The stepped change's box returns with its file's rows** after a hide or
  another scope, which drop every file's.
- **The bar ends in a menu, as a file tab's does** (owner's choice): a chevron
  pair there read as a close button beside the tab's own.
- **In Split a file all added or all removed shows full width** (owner's pick).
- **A switch between Unified and Split keeps the line at the top**, by the file
  tab's rule (files/file-tabs.md). Its row number would name another line, as a
  file has fewer rows in Split. The selection moves to its lines too, where a
  file tab lets it go.
- **A file's diff scrolls sideways on its own** (owner's ask). A trackpad
  gesture keeps the axis its first moving event chose, momentum included: chosen
  again at each event, a sideways swipe that leaned vertical for a moment would
  move the list. A new gesture starts at the system's start, or after a 200 ms
  pause, as Linux reports none.
- **Find searches the rows shown**, by the file tab's rules
  (files/file-tabs.md), so not folded or collapsed lines, nor a file not yet
  read. A file shown full width in Split is searched as shown, so a deleted
  file's lines are found.
- **The chosen match stays on its file's line as the list is built again.** Held
  by its item number, it would move onto another file's match once a file above
  it was read. It returns with its file's rows after a hide or another scope,
  unless a step or another search came first.
- **The scroll is saved by the file at the top and its line there**, so files
  coming or going above, folds or the other layout return to the same line.
- **When the file at the top leaves the list, the next one still listed takes
  its place**, else the nearest above. An agent committing file by file would
  otherwise send the reader back to the first file each time.
- **A selection stays within one file**, each file being its own text; copy
  across files was not wanted (owner). Copy leaves out the lines a fold hides,
  as the list does not show them.
- **A review card is an item of the list** (files/review-comments.md), whose
  items are any height, so it needs none of the blank rows a file tab opens.
- **A comment holds its lines and two either side out of a fold**, as does the
  composer: folded, a comment on an unchanged line could not be found.
- **A drag down the gutter stops at a fold and at its file's end**, and so does
  Comment on Lines: past either it would quote lines not on the screen.
- **A draft is kept while its file is collapsed, unread or off the list**, the
  last when its change is committed or discarded. Off the list, the draft does
  not stop a + on another file, which replaces it: the reader cannot reach it to
  finish it.
- **With nothing to show, the tab says why**, and under Modified offers Branch,
  which still shows the work once an agent commits
  (files/modified-and-branch.md).
- **A failed list drops the files another scope or base listed**, not being the
  changes asked for. One of the same scope and base keeps the files it has.
- **An image shows a notice and is never read**: the notice needs only its name,
  and its copies can be 32 MiB each.
- **Fold rows wear the waiting blue**, over a faint band of it, the theme having
  no fold key of its own.

## Costs

Left out for now:

- a VoiceOver rotor of the changes, which a spoken step stands in for, see
  [screen-reader.md](../appearance/screen-reader.md);
- find in files away from the screen: only files near it are read, so a find
  counts a file's matches once the list nears it.

## Reviewed and left as is

- **An opened fold is not moved when lines are added above it**: it is kept by
  the file on disk's line numbers, so an edit above shifts which lines show
  open. Re-anchoring folds as comments are would cost a quote per fold for a
  run-only convenience.
- **A file deleted after the tab read it keeps its last text**, as its file tab
  does, each file reading as its tab would; read afresh it shows its lines
  removed.
- **"Fold" for unchanged lines hidden in a file**: the design, the mockups and
  `git` itself say fold. The Files panel's "folded" is case folding, an
  adjective in another area, and renaming either is churn for no reader's gain.
