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
- **At most one a worktree**, never leaving it, as a file tab does not.
- **Saved under a key of its own, read lossily**, so an older build drops it as
  it drops file tabs.
- **A click on a Changes row shows this tab at that file** (owner's ask),
  opening it if closed and expanding the file if collapsed, rather than the
  file's tab; the Files page and Search still open the file's tab.
- **The row of the file at the top is lit in Changes**, noted after every
  layout. A clicked row stays lit until the reader scrolls: a file near the end
  cannot reach the top, and the click otherwise seemed to do nothing (owner's
  report).
- **The files are the Changes list's, in its order**, asked of the daemon with
  the panel's own listing order. A folder listed as a change, a submodule or a
  nested repository, is left out as the list leaves it.
- **It lists again when its worktree's files change**, as the daemon tells it,
  at a file tab's pace, and when the scope, the base or the diff algorithm
  changes. A changed file is read again once that list lands. The pace counts
  the list and the changed files' reads together: read as each change was told,
  a file an agent kept writing was read back to back, twice a save.
- **A new scope, base or algorithm throws away the list under way and every read
  begun under the old one.** A read kept from the old scope moved review
  comments to the wrong lines.
- **Each file is read by the file tab's reader, order and highlighter, four at a
  time**, so a file reads and colours the same in both. A file that changes
  while its read is out is read again when it lands, or its rows stayed stale.
- **Only the files near the screen are read** (owner's ask): those the list lays
  out, the screen and 400 points below and above it, bar collapsed ones. A file
  read once keeps its rows. One that changes while away from the screen keeps
  its old rows until the list nears it and its new read lands: dropped at once,
  a commit would empty the tab.
- **A hidden tab lets go of its rows and lists again when shown**, as a file tab
  is.
- **A file shows a notice and Open File in place of its rows where the files
  before it in the list hold 200,000**, and is read again once they hold fewer.
  One file past that by itself still shows. Counted over every file, a read of
  the first again put its own rows away for those of the files after it.
- **A list of files, each a box with a margin either side**, drawn by GPUI's
  variable-height list, so a header, its rows and its folds lay out alike and
  only what is on screen is drawn.
- **Three lines of context around each change, as `git diff` keeps.** An
  unchanged run shorter than four lines shows whole, its fold row saving little.
- **A fold's click shows every line it held.** Opened folds are kept for the run
  by the file on disk's line numbers, so a re-read keeps them, and opening one
  of the two folds a comment left leaves the other shut.
- **A header's chevron collapses its file, for the run only**, by tab and path;
  the owner did not need it kept across launches. The bar's menu collapses every
  file, or expands them all once every one is collapsed (owner's ask).
- **A header counts its file's rows once they are read**, and the Changes list's
  figures before that and while a change waits to be read again. The bar's
  totals add up the same.
- **The header of the file at the top is held over its rows** once its own has
  scrolled past (owner's report), keeping the box's rounded top. The next file's
  header pushes it up, and while pushed it takes no clicks: it reaches under the
  bar, where a click on Split would also open the file.
- **The header names the file, its folder dimmed, its change letter and
  counts**, a deleted file's name struck through, and ends in a button that
  opens the file by the Files panel's rule: text or an image in its own tab, a
  PDF in its default app on this machine, a link leading out refused. In a
  narrow tab the folder is cut at its start before the name loses a letter.
- **The change letter's square is the fill again over the header's own**, and
  the selection's colour where a theme's fill is opaque, as an opaque fill drawn
  twice reads as none. The header's two buttons light in the same colour.
- **The bar's step buttons go across files**: every change of every file is a
  stop, ordered by where it starts in the list, and a file still to be read is a
  stop at its header (owner's pick): it is then read, and the next step goes
  into its changes. A step counts from where a file tab's does. With no change
  to step to the bar has no arrows.
- **A step, or a click on a Review row, leaves three rows above its line**,
  under the held header, and a find match lands a third of the way down. A
  card's height is known only once it is drawn, so the list is moved again after
  the frame that draws one.
- **The stepped change is boxed, as in a file tab**, and the box stays on its
  change as files above it are read and as its own is read again. It goes as a
  file tab's does, and on a collapse, a fold opened or a layout switch. A hide
  or another scope drops every file's rows, so there it returns with its file's.
- **The bar carries the title, the file count, the totals, the step buttons and
  the Modified | Branch and Unified | Split switches**, the switches shared with
  file tabs, and ends in a menu as a file tab's bar does (owner's choice): a
  chevron pair there read as a close button beside the tab's own. The menu's
  glyph is an ellipsis in a circle. A narrow tab cuts the title and the count
  short first, so the switches and the menu stay in it longest.
- **In Split a file all added or all removed shows full width** (owner's pick).
- **A switch between Unified and Split keeps the line at the top**, by the file
  tab's rule (files/file-tabs.md): back in Unified a row Split pairs takes its
  removed line, which Unified lists first. Its row number would name another
  line, as a file has fewer rows in Split. The selection moves to its lines too:
  an added or kept line to Split's right side, a removed one to its left, a
  selection ending on the other side ending at the row's end. Find's chosen
  match moves as a file tab's does.
- **A file's diff scrolls sideways on its own** (owner's ask), its gutter and
  header staying put, as far as a file tab's text would. A trackpad gesture
  keeps the axis its first moving event chose, momentum included. Chosen again
  at each event, a sideways swipe that leaned vertical for a moment would move
  the list. A new gesture starts at the system's start, or after a 200 ms pause,
  as Linux reports none; a mouse wheel's notches each go the way they lean.
- **Find is the file tab's bar, keys and matching** (files/file-tabs.md), over
  the rows shown: folded and collapsed lines are not searched, nor a file not
  yet read. In Split it searches the file on disk's side; a file shown full
  width in Split is searched as shown, so a deleted file's lines are found, as
  in its file tab.
- **The chosen match stays on its file's line as the list is built again.** Held
  by its item number, it would move onto another file's match once a file above
  it was read.
- **The keys scroll the whole list**, as a file tab's do its text; with Shift
  they stop at the ends of the file selected in, over the rows shown.
- **The scroll is saved by the file at the top and its line there**, so files
  coming or going above, folds or the other layout return to the same line. A
  hidden tab, whose rows are let go, keeps its place the same way. The list
  waits at that file's header until its rows are read, and lets the place go at
  a scroll, a Changes click or a comment gone to, or once the file is off the
  list. Sideways scrolls are not saved.
- **A selection stays within one file**, each file being its own text; copy
  across files was not wanted (owner). It is made and copied as in a file tab,
  and find's chosen match becomes it. A drag past its file holds at the file's
  first or last line shown, and Copy leaves out the lines a fold hides, as the
  list does not show them. Held past the side, it scrolls that file's text.
- **Select All takes the file selected in, else the file at the list's top.**
- **Review cards show under their lines, each file's against its own rows**
  (files/review-comments.md). A card is an item of the list, whose items are any
  height, so it needs none of the blank rows a file tab opens.
- **A comment holds its lines and two either side out of a fold**, as does the
  composer: folded, a comment on an unchanged line could not be found.
- **A drag down the gutter stops at a fold and at its file's end**, and so does
  Comment on Lines: past either it would quote lines not on the screen.
- **A draft is kept while its file is collapsed, unread or off the list**, the
  last when its change is committed or discarded. The keyboard goes back to the
  tab where the card will not be drawn, and the card returns with the file's
  rows. Off the list, the draft does not stop a + on another file, which
  replaces it: the reader cannot reach it to finish it.
- **With nothing to show, the tab says why**: a spinner before the first list,
  no uncommitted changes with a hint to try Branch under Modified, no changes
  since the base under Branch, and only nested repositories changed. Under
  Modified a Show Branch button makes the switch where the project has a base.
- **A failed Branch read says so in place of the spinner**, in the Changes
  footer's words, while that base is still the one asked for. Files another
  scope or base listed go, not being the changes since it, and the bar has no
  count and nothing to step or find in, the list being unread; a failed read
  again of the same base keeps the files it listed.
- **An image, an empty, binary, too large, missing or unreadable file shows its
  notice** in its box, as its file tab would. An image's and one past the row
  cap carry Open File, as the file's own tab shows them. An image is never read:
  its notice needs only its name, and its copies can be 32 MiB each.
- **A deleted file keeps its last text, and a read git could not answer the rows
  before it**, by the file tab's rules (files/file-tabs.md).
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
