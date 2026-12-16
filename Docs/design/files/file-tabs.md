# File tabs

What a file tab shows and why each went the way it did. Newest at the bottom.
The Rust build's choices are marked where they part from the Swift build's.

- **One tab per file, its changes drawn inside it.** The user reads a file and
  its change as one thing, so there is no diff tab and no Show Diff button, bar
  the All changes tab, a whole worktree's review (files/all-changes-tab.md).
  There is no preview tab.
- **Read-only.** Editing is the editor's job, a click away in each menu.
- **A file opens in a tab by the clicked-link rule**, or as an image
  (files/image-tabs.md). The host's daemon decides, so a remote file opens the
  same way: by name, then by the file's start reading as text. A PDF opens in
  the desktop's own app on this machine and nowhere on a remote host. A file
  gone from disk is judged on git's copy. A link inside the worktree opens the
  file it points at; one leading out opens nothing.
- **A click that opens nothing beeps**, whether the rule refused the file, its
  host is not connected or a PDF is on another host. A helper's request does
  not, its answer saying why.
- **File tabs are a type of their own beside terminal tabs**, one order per
  group covering every kind. A tab holding a file would promise a pane tree it
  has not got.
- **The order is written into each group, and `tabs` kept in step**, so an older
  build reads its terminal tabs in the order this one drew them. It drops file
  tabs, saved under a key it ignores. The Swift build's saved file tabs load
  unchanged.
- **A file tab persists, its scroll saved at quit; its contents do not.** The
  scroll is held by the file's line at the top, as Swift's `scroll` key saves
  it, so hiding the tab, which drops its rows, a relaunch, a switch between
  Unified and Split and a new font size all return to that line. Written on each
  scroll, the workspace would save dozens of times a second; a crash loses what
  moved since the last quit. A Search page hit wins over the saved place. A
  sideways scroll, saved or left by a re-read, is held to the text's width.
- **A file tab never leaves its worktree**, a file belonging to the worktree it
  was opened in, so a drop on another row is refused.
- **The split buttons dim on a file or All changes tab rather than hide**:
  hiding them changed the strip's button width, and every tab resized on a
  switch.
- **A file tab's menu offers its file's row menu from the Files panel, then Move
  to New Group and Close**, no rename and no status to clear, a file tab keeping
  its file's name and running nothing.
- **A file too large, binary or unreadable offers Open in Editor under its
  notice**, in its tab and in All changes; a missing one has nothing to open.
- **Close Pane closes a file or All changes tab whole**, as it has no panes, so
  Cmd+W closes whatever is in front.
- **A deleted file's tab stays, struck through, with the last text it read**,
  until the user closes it, as Zed does, whatever git holds of it and however
  often it is read again; a hidden tab whose file is gone keeps its rows for
  this. One opened after the deletion shows git's copy removed, read by read.
- **A read git or the disk could not answer leaves the tab as it was**, its
  rows, selection, box and dot, as one failed git run says nothing of the file.
  Only a file back from a deletion shows the notice, its kept text being of the
  file that went.
- **A rename is a file gone and a file added**, renames being off everywhere. A
  case-only rename too, though the disk ignores case and opens the new spelling
  for the old: where git calls the path deleted and the disk spells it
  otherwise, it is gone. Cost: the old name's tab keeps its last text, as a
  deleted file's does, where Swift showed git's copy removed.
- **The tab shows the file on disk against `HEAD` under Modified, whatever the
  indicator says**, staged changes drawn hollow in the gutter and unstaged
  filled, as Zed does. Neither Zed nor VS Code has a staged-only view. Cost:
  under Staged Only a tab's counts can differ from its row.
- **Staged lines are found by diffing the index too, with the same algorithm**,
  or one edit splits into different hunks and no line matches.
- **The tab's diff uses the badge's algorithm**, so the two count an edit alike.
- **A tab re-reads when its daemon names its file, a folder above it, or a git
  change in its project.** The git watch sends the paths each batch touched,
  ahead of the frontmost and ignored-folder guards, since the window often sits
  beside the editor making the change. The status alone missed an edit that left
  the counts as they were. Cost: the watch settles a batch for 250 ms before
  naming it, where Swift heard the file system directly.
- **The strip's dot comes from the tab's own read**: gone is deleted, every row
  added is added, any other difference modified. Where rows cannot tell, for an
  image, a binary, too large, unreadable or empty file or one committed empty,
  the read asks `git diff --name-status`, so the dot counts from the same commit
  as the tab. Swift asked the status, or the Files panel's list under Branch,
  and had none while that was shut. A tab never read has no dot.
- **A hidden tab lets go of its rows and is owed its read**, keeping its strike,
  so content nobody sees holds no memory. Shown again it is read at once, not at
  its pace. Cost: its body and bar's counts are blank until that read lands.
- **A hidden tab's strike follows its file both ways**, by asking the daemon
  only whether the file is there. One found back is read whole before the strike
  goes, as a case-only rename leaves the old name openable on a disk that
  ignores case.
- **A 75 ms settle and a pace of ten times the last re-read's cost**, so an
  agent rewriting a file in bursts costs at most a tenth of a core. A change
  during a read reads once after it.
- **A read running as the scope, algorithm or base changes is thrown away**, and
  the next runs at once: it landed the old diff under the new switch and paced
  the right read out by ten times its own cost.
- **A file tab is capped at 1 MiB, on disk and on its committed side.** That
  side's size is asked first, so a small file whose last commit is huge never
  diffs into memory. A line is drawn cut at 10,000 characters, a 1 MiB file
  being able to be one line, and the highlighter stops at the cut: a comment or
  string open past it coloured every row below.
- **Text is UTF-8, else Windows-1252**, Latin-1 as files hold it, the open rule
  admitting any text-typed file; git copies the file's bytes into the diff, so
  it is decoded the same way. A zero byte in the first 8,000 makes it binary, as
  git judges. Swift's NSString also guessed Shift-JIS and MacRoman.
- **Rows are built and highlighted off the main thread**, and drawn as one list
  of fixed-height rows, so a 1 MiB file draws only the rows in view. A first
  read shows its text before its colours: in a release build a parse took 35 ms
  for 5,000 lines of Swift, 390 ms for 20,000 of Svelte, and the first Swift
  file 165 ms more to compile its query. A later read lands with its colours, or
  they would go out at each save; Swift kept the old ones on until then. The
  file on disk's side is parsed whole and the committed side only within its
  removed runs, as a fold or a cut would otherwise parse wrong. A `#!` line
  names the language from the file on disk's first line, the committed one only
  where the file is gone.
- **A file tab has its own font and size**, in Settings > Appearance, not the UI
  size less one: code read at the UI's size was too small for some and too large
  for others.
- **No soft wrap**, split rows holding one height only where neither side wraps.
  Both columns scroll sideways together (owner's pick), in the tab's own width,
  until the widest line ends 24 points inside its column. That line is measured
  as drawn: counted by its characters, one of CJK or emoji stopped short. Only
  lines that could be widest are measured, judged by one ideograph's and one
  Hangul syllable's width: measuring all 3,000 lines of Chinese took 77 ms in a
  debug build, against 5. A trackpad gesture moves the text or the rows, never
  both, by the All changes tab's rule (files/all-changes-tab.md).
- **The tints are painted behind the text, edge to edge.** The base themes take
  Claude Code's diff colours, so a diff reads the same in a file tab as in the
  agent beside it. Cost: on the dark base, green strings on the added green lose
  contrast, which lighter tints once avoided.
- **A theme's translucent code colour is laid on as a fade.** GPUI lays a
  highlight's colour over the text's and keeps the text's alpha, so a comment
  drawn plainly came out the text's colour. Comments are italic, as in Swift.
- **The words a changed line differs in are painted darker over its tint.** A
  run of removed lines and the added run after it are diffed by word as one
  text, whitespace runs one token, so a rewrap's moved words and breaks still
  match. A run sharing under half of its shorter side is a rewrite and marked
  nowhere. A run too costly to diff whole is paired line with line instead. The
  Rust build weighs a word by its UTF-8 bytes where Swift counted UTF-16 units.
- **A tab is drawn as spaces to the next fourth column**, so what follows lines
  up. Swift's stops stood 28 points apart whatever the font's size, 3.9 columns
  at the default one. A carriage return, form feed or other break inside a line
  is drawn as its picture and copied as it was, git ending a line at a newline
  alone.
- **Find is the app's own floating bar** at the tab's top right,
  appearance/window-chrome.md having ruled out a find strip. Cmd+F opens it,
  Cmd+G and Shift+Cmd+G step, Return steps on and Shift+Return back, Escape or
  Option+Cmd+F closes it. On Linux Ctrl takes Cmd's place and Escape alone
  closes it.
- **Cmd+F finds the text selected on one line**, once, by a pane's rules
  (terminals/find.md), and from the first match, not the one selected.
- **Find searches the line as the file holds it**, so a tab is found by a tab
  and not by the spaces it is drawn as.
- **Find compares bytes where the find text and the file are both ASCII**, one
  walk of the folded bytes (Knuth-Morris-Pratt) with matches kept leftmost and
  apart, and folded letters otherwise, as Foundation's search gave Swift: `é`
  matches however its accent is written, `e` does not match inside it, and `ss`
  finds `ß`. Unlike Foundation, an accent alone is not found, nor one person in
  a family emoji. Comparing the find text at each start
  was text times find text: 10,000 `=` and an `x` over 1 MiB of `=` ran past a
  minute per keystroke.
- **A match is scrolled to only as far as shows it, down and sideways**, and not
  at all where it shows, as AppKit scrolls to a range: the rows jumped on each
  step, and a match past the side stayed out of view. Shift and a key show the
  end they moved the same way.
- **Only a new find text or a step moves the selection**: a re-read keeps the
  nearest match. Text the Search page sets in the field searches once; the
  field's echo of it is no new text, or it took the selection back to the first
  match after the page's line had placed it.
- **A file opened from the Search page lands on the hit's line with the page's
  find text selected there**, a pattern search passing no text, its text being
  no literal to find. A read still out holds the line until it lands.
- **Unified or Split is one choice for every tab, kept with the settings**, so
  the next file opens as the last was read. A file only added to or only removed
  from stays Unified and offers no switch: one side would be blank.
- **A new file git ignores shows as it is**, not every line added: the badge and
  the panel count it as no change.
- **Find in a split searches its right side**, the file on disk, the left being
  what the file was.
- **A saved file tab whose path leaves its worktree is dropped on load**, as is
  one whose id another tab holds or whose path another tab shows: a hand edit
  could otherwise point a tab anywhere.
- **Arrows in a file tab's bar step from change to change.** A change is a run
  of rows other than context, a split side's padding included, so a removal is a
  stop in either layout. A step counts from the change it last landed on, else
  from the selection, whichever is in view, else from the first row in view, so
  a scroll by hand then a step lands below what was read, not back at the top.
- **Steps stop at either end and the arrow with nowhere to go greys out**, the
  user's choice over wrapping as find does. The two arrows sit in one well, as
  the switches' segments do.
- **The change a step lands on is boxed** until a click, key or find selects
  outside it, so with several in view the box shows which one the next step
  counts from. The box is the file's text colour softened, not a theme key,
  every theme's text reading against both tints. It stands around the text
  alone, on each side of a split, and runs on past a card inside its change.
- **A re-read keeps the box by the committed lines its change replaces**, or for
  lines only added the gap they fill, as an edit never renumbers those. A commit
  or checkout does, told by the committed text's digest: only then is it the
  nearest change under the same line holding the same first line with a letter
  or digit, `}` repeating across a file. Found by neither, the box goes: a lost
  box costs one press, and a wrong one the reader's place.
- **The step buttons are chevrons**, as the All changes mockup drew them, in a
  file tab's bar and the All changes bar alike (owner's pick, 2026-11-17).
- **The bar reads `src › tabs › name.rs`, the counts, then the arrows, scope and
  layout switches, and ends in the file's menu**, the one a Files panel row has.
  Where the switches do not fit beside the name, all of them move to one View
  Options menu, a section each with the choice checked. The folder gives way
  first and never moves the switches: cut at its start, then hidden under about
  eight letters. A long name is cut last.
- **Every read of a worktree file passes the same link check, not only the
  open**: a folder swapped for a link out after a tab opened rendered the
  outside file as context rows. A path leading out reads as gone, as git sees
  it. Each part of the path is checked as a link, a dangling one included.
- **A Markdown or SVG tab also offers Source | Rendered**, its own concern
  (files/rendered-tabs.md). The Rust build draws the source only so far.
- **Text selects as a Mac text view's does.** A drag selects, Shift-click grows
  the selection, a double-click takes a word and a triple-click the line with
  its break, and a drag from either grows by words or lines. ⌘A selects all and
  ⌘C copies; off macOS Ctrl+A and Ctrl+C, a file tab running no shell. A drag
  held above or below the rows scrolls a row each 15 ms, as a pane's does, and
  one held past the text's side scrolls it sideways by as much. On Linux a drag
  or Select All also fills the selection clipboard.
- **The keys scroll, and Shift with them selects.** Up and Down go a row, Page
  Up and Down a page less a row, Home, End, ⌘↑ and ⌘↓ (Ctrl+Home and Ctrl+End on
  Linux) to either end. Shift grows the selection from the end last moved, else
  from the first row in view. Swift's Up and Down moved a caret it never drew,
  so the keys seemed dead until it left the view; with no Shift, Left and Right
  do nothing here.
- **A right click on the text offers Copy**, on the selection it falls in, else
  on the word there, which it selects. macOS's own items, Look Up, Share and
  Services, have no GPUI call to fill them.
- **Copy takes the file's text, never the gutter**: no numbers or signs, a tab
  drawn as spaces copied as the tab, and a cut line whole where the selection
  reaches its mark. A Unified selection holding both removed and added rows
  copies each row it reaches whole, as `git diff` prints it, `-`, `+` or a space
  first, as Swift did; any other selection copies its text, a removed line's
  included.
- **In Split a selection keeps to the side it began on**, a drag into the other
  side reaching the end of its row, and copies without the padding rows. A
  switch between Unified and Split lets it go.
- **Not built: a second selection with Cmd, a column with Option, and dragging
  selected text out**, which AppKit's text view gave Swift.
- **A re-read keeps the selection on the same rows**, the copy nearest where
  they were, and lets it go once one of them changed, as Swift did. A hidden tab
  lets it go with its rows.
- **Find's chosen match becomes the selection**, so Copy after a find takes the
  found text. Cost: a click elsewhere leaves that match tinted as chosen, where
  Swift's tint moved with the click.

## Reviewed and left as is

- **A tab read through a git change records no signature** (2026-11-12), so the
  next change in its folder reads it once more. Recording one after the read
  could hide an edit made between the read and the stat.
