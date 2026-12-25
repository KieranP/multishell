# Lists and matching

What the quick switcher lists empty and typed, how places and files match and
rank, the files it reads, the menu commands it offers, and what a choice opens.
The code is `crates/multishell/src/quick_switcher/`.

- **Empty, All lists who is waiting, longest first, then the worktrees turned to
  lately**, so Return on an open box answers the agent that has waited longest.
  With neither, it lists every worktree, so a first launch never opens on
  nothing.
- **Typed, a waiting agent, and only the agent, is lifted by a fixed amount.**
  It rises over a slightly better match, never over a row the text names far
  better. A failed agent waits with the waiting, as the Agents Dashboard's lane
  holds both.
- **A place reads as its path from its project down**,
  `billing › main › Claude Code`. The owner chose this over a title with its
  place beside it.
- **A place matches by letters in order through its path**, a run of letters
  keeping the bonus of where it starts, as fzf scores, and the best of the
  alignments from each place the first letter is. Scoring each letter alone put
  `pricing-order-test` above `fix-port-block` for `port`; the first alignment
  alone matched `main` scattered through the project's name. A word may instead
  match the start of a word after the path, so `api` finds an agent by its
  pane's title; scattered letters there matched nearly everything.
- **Letters compare case and accents set aside**, with `ß` read as `ss`, as
  `folded_contains` compares everywhere else. A bold letter traces back to the
  title's own character, so `strasse` bolds the whole of `Straße`.
- **A file matches by every word inside its path**, the Files panel's byte
  search, not the letters in order. A repository of 200,000 paths is searched on
  every key, and the ordered match is too slow for that. An ignored file scores
  one point under a tracked one, so `main.cpp` beats the `main.o` beside it.
- **Only the best hundred paths are kept as the listing is walked**, never all
  the matches sorted, since one letter names nearly every path. Files and All
  share them, so Tab between the two reuses the search, kept until the text or
  the listing moves.
- **Files are the ones the Files panel last listed, or else the switcher's own
  read of the selected worktree**, made only once Files or text in All needs
  them, in the Files page's order, as a large repository's read is not worth
  paying for Commands or an empty box. Git is asked where the panel holds no
  list or git's marks on the files have moved since; a list held is searched
  meanwhile. It is asked at most once an opening: one that failed, on a broken
  index or a folder git refuses, would otherwise run again on every key, and
  nothing re-reads it on a checkout while the box is up. Show Hidden Files
  turned while it is up lists them again, what was listed staying until the new
  read lands.
- **A file a sparse checkout leaves off disk is not listed**, as it would not
  open.
- **A file whose deletion is staged is found by its name too**, from what
  changed since `HEAD`, as no other list of git's still holds it. One deleted in
  a commit on the branch is not, though a Branch list names it.
- **Empty, Files lists what changed, a hundred at most**, from that same read's
  changes, kept in one pass as a search keeps them. A list the panel read under
  Branch counts from the base, so its files are searched and its changes left
  out: they are git's to answer.
- **Two menu items whose titles differ by an ellipsis alone list once**, two
  actions named so, say: a path chooses the first of them, so a second row would
  run the wrong one.
- **Commands are the menu bar's enabled items, read from the menus as the box
  opens**, so the list never drifts from them, with their keys as the menu draws
  them. Left out: the switcher's own two, Undo to Select All in Edit, the finds,
  the themes, full screen, the Hide items and the Window menu, which every app
  has or which mean nothing from here. Show Hidden Files reads Toggle Hidden
  Files, a tick's title naming a state in a row with no unticked box.
- **A command chosen runs as the user's own click would**, on the pane the
  switcher was over: the keyboard goes back to the pane first, then the item
  runs. One greyed since the box opened does nothing.
- **A place chosen selects its worktree and reveals it in the sidebar**, so the
  row it went to shows. A tab or pane row shows its tab and focuses the pane.
  One being created or removed, or whose stage failed, comes into view with its
  stage's pane over its tabs, as a click on its sidebar row does.
- **Recent is runtime state**, the worktrees selected this run, newest first,
  fifty kept and six listed, the one in view left out. One that goes is
  forgotten, so it is not back with its project. A project chosen opens the
  worktree of it turned to last, else its main one, else its first.
- **A tie goes to the shorter path, then the row's kind.** The shorter path is
  the more general place, so a project's own name lists the project above
  everything under it; added to the score, the kind would outweigh a better
  match.
- **Rows list in the sidebar's order**, so a tie in the score falls as the user
  sees it.
- **A choice that cannot be made leaves the box down and says why to a
  request**: a row whose worktree, tab or pane has gone; a worktree whose folder
  is missing or not answering; a project with no worktree.
- **A file chosen opens as a tab by the Files page's rule**, and expands its
  project in the sidebar once it has.
- **It takes down the Agents Dashboard or Debug Info it was chosen over**, once
  it has opened and without a select: that opens a first tab in a worktree with
  none and can ask the trust question. A file that does not open leaves either
  up, as does one opening after it was raised.

## Reviewed and left as is

Raised by reviews and settled; a review need not raise these again.

- **A failed read listing nothing that changed.** A status holds counts alone,
  its changes being part of the read that failed, and what breaks the one, a bad
  index, breaks the other.
- **Places rebuilt and ranked on each render.** A few hundred rows, each title
  folded once, take well under a millisecond; only the file search, over up to
  200,000 paths, is kept between renders.
- **A lone combining mark before a ligature shifting the bold letters.** Tried
  with `\u{301}ﬁt`; the letters bolded were the ones matched.
- **A project whose last worktree's folder has gone not falling back to its main
  one.** The missing-directory alert says why, and the main worktree is a row of
  its own; probing each recent folder first could block on a mount that hangs.
- **A project row matching by a parent folder of its path.** Typing `work` lists
  the projects under `~/Work`, as a project's name lists its worktrees; places
  stop at eight, and a title match outweighs a location's.
- **A pane's row not found by its worktree's own name.** Agents and tabs read
  `project › branch › name`, as asked, so `port fix` finds the worktree named
  Port fix and not the panes in it.
- **A run starting at a later word missed after an earlier word start.** Each
  letter takes the first word start that has it; finding the best of every such
  choice is a search per title on every key.
- **Each arrow press building the rows again.** It is the same build as a
  render, above, well under a millisecond.
- **`FoldedCharacters` maps offsets one to one where the fold kept the count.**
  A lone combining mark survives folding, so no title was found whose fold drops
  one character and doubles another.
- **The worktree selected at launch noted in Recent.** Recent leaves out the
  worktree in view, so it shows only once the user has moved on, which is when
  it is a place they were.

## Checked by hand

What tests cannot reach, to check in `make run` before a release:

- Choosing a command runs it on the pane the switcher was over, as its menu item
  would with that pane focused.
