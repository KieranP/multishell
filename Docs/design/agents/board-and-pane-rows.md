# The board, pane rows and agent marks

The board that shows the agents, the sidebar's pane rows and the mark each agent
is drawn as. Newest at the bottom.

- **The Agents Dashboard is a roster, not a queue.** Every open pane has a card,
  so nothing is hidden by having been looked at.
- **Failed waits with Waiting, not in Done**: a failure wants the user, which is
  what that column means, and Done keeps one meaning.
- **They part on a dead process**: a question was a claim about that process and
  goes with it; a failure outlives the thing that failed and stays.
- **The filter decides membership alone.** A shell it lets in lands where its
  state says, the injected integration already reporting a command started and
  finished, so a build is Working and a failed test suite waits.
- **No duration floor, though the banner policy has one**: a banner interrupts,
  a card does not, and the sidebar dot already goes green for a trivial command.
- **The filter lives on the model, not the view**, because the Dock badge counts
  what the Waiting column shows and must read the same flag.
- **The filter is saved in the workspace**, so someone who watches their shells
  on the board no longer turns it on at every launch. Cost: a toggle schedules a
  save.
- **While the board is up, nothing acting on "the tab in front" acts**: closing
  would end a shell nobody can see, opening would make a tab that appears only
  once the board is left.
- **Showing the board also means no pane is shown**, or the selected worktree's
  Done states would clear as it opens and their cards reach Idle without passing
  through Done. The board takes the keyboard, so each pane tells its daemon it
  is no longer seen; hiding it hands the keyboard back to the selected worktree.
- **The board stands in for the selected worktree in the sidebar**: its row
  takes the selection wash and the worktree's row and pane rows give it up, as
  they do for a create's stage. Selecting a worktree, a pane or a tab hides the
  board.
- **An agent's pid is polled by its host's daemon, board or no board**, since
  the daemon cannot tell whether a board is open (agents/background-work.md).
  The Swift app polled only while the board was up.
- **The shell's word that its foreground command returned drops the agent at
  that prompt too**, at once rather than at the next poll, so the Dock badge and
  the rows lose a quit agent as its prompt comes back.
- **Four columns are always drawn, empty or not.** Labelled columns say what the
  board is for, where a page in their place says only that it is not working.
- **An empty board adds one line saying what would put something on it**, since
  without a report nothing can know an agent is at a prompt. Not gated on hooks
  being installed: one agent's being in place says nothing about the agent at
  the prompt.
- **The board is built on each change of a pane's summary or of the store**, not
  on render: the Dock badge and the sidebar's counts read it with the board
  closed, and a hidden window renders nothing. Cost: any store write rebuilds
  every card, a focus change included.
- **Newest first everywhere**, so an arriving card pushes the rest down a place
  and nothing else about a card moves on its own.
- **Columns share the room down to a floor and the board scrolls past it**, a
  partial column at the edge saying there is more.
- **No end arrows**, which the tab strip needs because a tab scrolled out of
  sight is one you forget exists; the board has four fixed columns.
- **No line of output on a card**: each read of a pane's text takes the engine's
  renderer lock on the main thread, a cost paid per card every time a line would
  refresh.
- **The selected worktree lists its panes in the sidebar**, one row per pane,
  not per tab: a tab was the row first, and a split's second pane, with its own
  agent and dot, was nowhere.
- **A split's panes carry a split glyph and their position**, since a renamed
  tab names every pane alike and two plain shells both read as the shell. The
  rows and positions run in reading order, as Focus Next Pane does: the split
  tree's own order numbered a grid's lower-left pane before its upper-right.
- **The worktree row keeps its terminal count while its panes are listed**,
  though the rows under it say it again (REVERSAL, mockups 2026-11-05). Dropped,
  the selected row's pull request and CI glyphs sat a capsule further right than
  every other row's. The capsule is at least two digits wide for the same
  reason. A row with no terminals keeps no room for it (user, 2026-11-05): the
  empty slot left that row's other badges stranded off the edge. Cost: on such a
  row the services glyphs sit a capsule further right than on rows with
  terminals.
- **The active tab's focused pane is bold, one per worktree**: with two groups
  two tabs are on screen, and two bold rows read as two selections.
- **Only the selected worktree's panes are listed**, so a project with many
  panes does not become that many rows. Cost: selecting a worktree shifts every
  row under it.
- **Each pane row's height is what the sidebar's block height counts off**, or
  the drop indicator lands in the wrong half.
- **An agent is drawn as its own mark**: a mark is recognised without reading,
  which is all a slot at the smallest UI font can carry; letters at that size
  are pairs a glance has to tell apart on shape alone. A stock symbol per agent
  is a mapping nobody can learn.
- **One `.svg` per mark, not hundreds of lines of path calls**: the art is data,
  a mark can be replaced without touching code, and a diff of a new mark is one
  line. Each is one path with no fill of its own, so GPUI's renderer tints it as
  it tints the chrome's glyphs; a test loads every file.
- **All five are traced from the projects' own icon sets and icons**, the shape
  being what is recognised.
- **One outline is sampled from the icon itself**, radii from its centroid
  through a smooth curve: regular lobes were tried by hand, and neither is that
  irregular shape.
- **Two marks run to the edges of their square** rather than sitting inset,
  those icons being the mark itself with no padding of their own.
- **One prompt is cut out of its blob rather than drawn over it**, so one fill
  colour carries both.
- **Two are alike at tab size and told apart by their tint**, which is the
  projects' doing and not something to fix by drawing either one wrong.
- **A mark black or white upstream is drawn in the text around it**; the rest
  carry the project's own colour as the built-in themes' `ui.agent_marks`, which
  a user theme may change or empty.
- **Cost: a mark redrawn upstream is wrong here until someone notices**, a trace
  is only as good as its source, and the programs that traced these are not in
  the tree. The `.svg` is the artefact and the thing to edit.
- **A mark is drawn, so it is said**: a tab and a pane row name their agent
  after their title, and drop it where the title is the agent's name.
- **The fallback is letters rather than nothing**, so a command the user typed
  and an id a newer build stored both draw something.
- **A typed agent is known from the command, not only from its hooks**, so
  typing an agent's name in a plain shell marks the pane with no hooks
  installed. The injected integration carries the program's name, first word and
  no path.
- **That answer is held only while the command runs.** Any report from the shell
  itself that names no command takes it back: the prompt coming back, the shell
  exiting, or the next command.
- **Keyed on the report having no agent, not on its state**: an agent's own
  hooks report running all through a turn and name themselves, and clearing on
  those would drop the shell's answer the moment it started working.
- **Which reports are the shell's is a field it sets**, not a guess: the helper
  is documented for the user's own scripts, and one run inside a turn reports
  with no agent and no command; read as the shell's, it would blank the mark.
- **Matched on the executable alone**, so a wrapper invocation is nobody: the
  word is the command. A leading assignment, `command`, `env` or `exec` is
  stepped over first, and bash, which splits the line on spaces itself, steps
  over a quoted value holding one up to its closing quote.
- **Only a word naming an agent's executable goes on the shell's own line**, the
  shell matching it against the list it was generated with, so no word needs a
  JSON escape. Cost: a script of the user's named after an agent marks its pane
  as that agent.
- **The state dot badges the mark instead of taking the slot.** A tab has one
  leading slot, which used to hold either the dot or the tab's kind.
- **The dot sits on the mark's lower-right corner, ringed in what is behind
  it**, so a row says what is running and how it is doing at once, covering the
  mark's edge rather than the middle that carries the shape.
- **Covering part of the mark is the right trade**: a state is read down a whole
  strip, a mark only where the eye already is, and an idle pane draws the mark
  whole.
- **The sizes were set by rendering the shapes from tab size up and looking**,
  which threw out a hand-drawn mark that read as an animal at tab size.
- **A mark that only works blown up is no mark**, and the box cannot grow: the
  tab floor holds only what a tab already draws at the smallest UI font and a
  short title.
- **The tab's dot keeps its click**, which clears a stale Working state, and the
  whole glyph is now that target, reaching as far as the scaled badge does.
- **A split tab loses its split symbol where an agent is at the prompt**: one
  slot draws one thing, and which agent is working matters more from across a
  strip than which tabs hold two panes. The row still says split to a screen
  reader.
- **A pane row says its state on its right edge, with how long**, and its mark
  carries no corner dot: the corner dot was small beside the mark and said
  nothing of time. The tab strip keeps the corner dot. Cost: the selected
  worktree's pane rows keep a ten-second clock of their own, board open or not,
  and a time under a minute lags by up to the tick, as a card's does.
- **A pane row's title is caption-sized**, 11 pt at the default 13, where at
  badge size it was the smallest text in the sidebar. The row keeps its height,
  so nothing below moves (mockups, 2026-11-05).
- **A board card draws a dot only where its column does not say the state**,
  which leaves Failed, waiting in the Waiting column (2026-11-08). A dot
  repeating its column's name was noise on every card. Failed's sits before the
  mark rather than on its corner, so it covers nothing and needs no room
  reserved past the mark as it scales.
- **Waiting is "Waiting on you" wherever it is named** (owner's choice,
  2026-11-29): the column, the board's header, the switcher's section and rows,
  tooltips, VoiceOver, the notification's body and its settings row. The column
  said "Waiting for you" and a row "Waiting for input" beside the switcher's
  "Waiting on you". An agent's question with no words of its own still reads "An
  agent needs your input", being a question rather than the state.

- **The board's key is ⌘⇧A on macOS and Ctrl+Alt+A elsewhere**: Ctrl+Shift+A is
  the terminal's Select All off macOS, as Ghostty binds it.
- **The Dock badge counts the Waiting column as filtered**, set through AppKit's
  dock tile, which GPUI does not reach. On Linux it goes out as Unity's
  LauncherEntry signal for `multishell.desktop`, over one session-bus
  connection held for the run, as a dock drops the count when its sender goes.
- **A banner's tag is its pane's or worktree's id**, which outlives a run, so
  launch takes back a banner for every saved pane and worktree rather than a
  list of what the last run posted. An unbundled build posts none, the
  notification centre needing a bundle.
- **A macOS banner plays the system's notification sound, in front or behind.**
  GPUI's banners carry no sound and its delegate drops one while the app is in
  front, so `mac-usernotifications` posts them. Cost: a click on a banner the
  last run left opens the app and not its pane.
- **The first banner waits for the permission dialog**, and of what was said
  meanwhile only each pane's latest is posted.
- **On Linux GPUI posts them and asks for no sound**; the desktop decides.

## Reviewed and left as is

- **The pane rows' clock runs while every pane is idle** (round 1, 2026-11-04):
  one body run every ten seconds, each idle row comparing equal and skipping its
  redraw. Gating the task on a rail would restart it as panes change state.
- **A card passes `PaneGlyph` a ring fill it never draws** (round 3 of the dot
  scale review, 2026-11-08): the card's mark has no badge now, and a second
  initialiser for one caller would be more than the unused argument costs.
