# The board, pane rows and agent marks

The Agents Dashboard ("the board"), the rows of the selected worktree's panes in
the sidebar, and the mark and state dot of a pane.

## The board

- **The board lists every open pane that runs an agent or a project action**,
  whatever its state, so nothing leaves the board by having been looked at.
  "Show all terminals" adds the plain shells.
- **A failed pane is in "Waiting on you", not in Done**: a failure wants the
  user, which is what that column means, and Done keeps one meaning.
- **When a pane's process dies, a question goes and a failure stays**: the
  question was the process's own, and a failure outlives what failed.
- **A shell on the board lands in the column its state says**, as an agent does.
  The shell integration reports each command's start and end, so a build is
  Working and a failed test suite waits.
- **A command of any length gets a card's Done**, though a banner needs ten
  seconds: a banner interrupts, a card does not.
- **The Dock badge follows "Show all terminals"**, as it counts what the Waiting
  column shows. The setting is saved, so someone who watches their shells on the
  board turns it on once.
- **While the board is up, commands on "the tab in front" do nothing**: closing
  would end a shell nobody can see, and opening would make a tab that appears
  only once the board is left.
- **Showing the board also means no pane is shown**, or the selected worktree's
  Done states would clear as it opens and their cards reach Idle without passing
  through Done. The board takes the keyboard, so each pane tells its daemon it
  is no longer seen; hiding it hands the keyboard back to the selected worktree.
- **The board stands in for the selected worktree in the sidebar**: its row
  takes the selection wash and the worktree's row and pane rows give it up, as
  they do for a create's stage. Selecting a worktree, a pane or a tab hides the
  board.
- **Four columns are always drawn, empty or not.** Labelled columns say what the
  board is for, where an empty page would only look broken.
- **An empty board adds one line saying what would put something on it.** It
  shows whether or not hooks are installed: one agent's hooks say nothing about
  the agent at the prompt.
- **The board is built on each change of a pane's summary or of the store**, not
  on render: the Dock badge and the sidebar's counts read it with the board
  closed, and a hidden window renders nothing. Cost: any store write rebuilds
  every card, a focus change included.
- **Each column is newest first**, so an arriving card pushes the rest down a
  place and cards never move otherwise.
- **Columns share the width down to a smallest size, then the board scrolls
  sideways**, a partial column at the edge saying there is more.
- **A card shows no line of the pane's output**: each read of a pane's text is
  work on the main thread, paid per card every time a line would refresh.
- **A card draws a state dot only where its column does not say the state**,
  which is a failure in the Waiting column. On every card it would only repeat
  the column's name. The dot sits before the mark, not on its corner, so it
  covers nothing.
- **The state is "Waiting on you" wherever it is named**: the column, the
  board's header, the switcher's section and rows, tooltips, screen readers, the
  notification's body and its settings row. An agent's question with no words of
  its own reads "An agent needs your input", as that is a question, not the
  state.
- **The board's key is ⌘⇧A on macOS and Ctrl+Alt+A elsewhere**: Ctrl+Shift+A is
  the terminal's Select All off macOS, as Ghostty binds it.

## Pane rows

- **The selected worktree lists its panes in the sidebar**, one row per pane,
  not per tab: a split's second pane has its own agent and dot, which a row per
  tab could not show.
- **A split's panes carry a split glyph and their position**, since a renamed
  tab names every pane alike and two plain shells both read as the shell. The
  positions run in reading order, as Focus Next Pane does.
- **The worktree row keeps its terminal count while its panes are listed**,
  though the rows under it say it again. Without it the selected row's pull
  request and CI glyphs would sit further right than every other row's. The
  count's capsule is at least two digits wide for the same reason. A row with no
  terminals keeps no room for it, as an empty slot would leave its other badges
  stranded off the edge. Cost: that row's glyphs do sit further right.
- **The active tab's focused pane is bold, one per worktree**: with two groups
  two tabs are on screen, and two bold rows read as two selections.
- **Only the selected worktree's panes are listed**, so a project with many
  panes does not become that many rows, and none while a create's or removal's
  pane covers its tabs, where a click could focus nothing on screen. Cost:
  selecting a worktree shifts every row under it.
- **A pane row says its state on its right edge, with how long it has stood**,
  and its mark carries no corner dot, which would say nothing of time. The tab
  strip has the corner dot instead. A row too narrow for everything cuts its
  title first, down to `abc…`, then gives up the worker chip, then the time.
- **That time is redrawn every ten seconds, and only while a row shows one**, as
  a redraw of an idle window brings back the GPU's memory
  ([memory.md](../../develop/memory.md)). Cost: a time under a minute lags by up
  to ten seconds, as a card's does.
- **A time in a state counts time the machine slept**, on a row, a card, a
  worker and an action's run: an agent left waiting overnight has waited all
  night.
- **A pane row's title is caption-sized**, 11 pt at the default 13. A size
  smaller, it would be the smallest text in the sidebar.

## Agent marks

- **An agent is drawn as its own mark**: a mark is recognised without reading,
  which is all a slot at the smallest UI font can carry; letters at that size
  are pairs a glance has to tell apart on shape alone. A stock symbol per agent
  is a mapping nobody can learn.
- **Each mark is one `.svg` of one path with no fill of its own**, so it can be
  replaced without touching code and is tinted as the window's glyphs are.
- **Five marks are traced from the projects' own icons**, the shape being what
  is recognised. Two of them look alike at tab size and are told apart by their
  tint: the projects chose that, and drawing either one wrong would not mend it.
- **An agent with no art is drawn as two letters**: Antigravity, the user's
  custom command, and an id a newer build stored.
- **A mark that is black or white upstream takes the colour of the text around
  it.** The others have the project's own colour, in the built-in themes'
  `ui.agent_marks`, which a user theme may change or empty.
- **Cost: a mark redrawn upstream is wrong here until someone notices.** The
  programs that traced these are not in the tree, so the `.svg` is the thing to
  edit.
- **A screen reader is told the agent**, as a mark is only drawn: a tab and a
  pane row name it after their title, unless the title is the agent's name.

## Which agent is at the prompt

- **An agent typed at a prompt is known from the command**, so it marks its pane
  with no hooks installed. The shell integration reports the command's program
  name, without its path.
- **That mark lasts while the command runs.** The next report from the shell
  itself takes it back: the prompt returning, the shell exiting or the next
  command. So a quit agent leaves the rows and the Dock badge as its prompt
  comes back, not at the next poll.
- **Only the shell integration's own reports take it back**, told by a field
  they set. A user's script run inside an agent's turn may report too, naming no
  agent, and must not blank the mark.
- **The match is on the program's name alone**, so an agent started through a
  wrapper marks nothing until its hooks speak. A leading assignment, `command`,
  `env` or `exec` is stepped over first. Cost: a script of the user's named
  after an agent marks its pane as that agent.

## The state dot

- **On a tab the state dot sits on the mark's lower-right corner**, ringed in
  the colour behind it, so one slot says what is running and how it is doing. It
  covers the mark's edge, not the middle that carries the shape. A state is read
  down a whole strip, a mark only where the eye already is, and an idle pane
  draws its mark whole.
- **A mark is judged at tab size.** One that reads only when enlarged is no use,
  and the slot cannot grow: a tab at its narrowest has room only for the slot
  and a short title.
- **A click on a tab's mark clears its state**, for a Working gone stale. The
  whole mark is the target, as the dot alone is small.
- **A split tab with an agent at the prompt shows the agent's mark, not the
  split symbol**: which agent is working matters more across a strip than which
  tabs hold two panes. A screen reader still hears that the tab is split.

## The Dock and banners

- **On Linux the badge goes out as Unity's LauncherEntry signal** for
  `multishell.desktop`, which docks such as Dash to Dock and Plasma's read. A
  dock drops the count when its sender goes, so one session-bus connection is
  held for the run.
- **Launch takes back every banner the last run left**, as each describes an
  agent the quit may have ended.
- **An unbundled macOS build posts no banners**: the notification centre needs
  an app bundle.
- **A macOS banner plays the system's notification sound**, whether or not the
  app is in front. GPUI's banners carry no sound and are dropped while the app
  is in front, so `mac-usernotifications` posts them. Cost: a click on a banner
  left up after a quit opens the app and not its pane.
- **The first banner waits for the permission dialog**, and of what was said
  meanwhile only each pane's latest is posted.
- **On Linux GPUI posts them and asks for no sound**; the desktop decides.
