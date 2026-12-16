# The command line's requests

The command line's requests on the reports' socket. Newest at the bottom.

- **The command line's requests share the reports' socket.** A second socket
  would need its own claim, and its name would eat into the `sun_path` budget a
  worktree's variant already spends (develop/state-on-disk.md).
- **A request and a report tell themselves apart by shape**, so neither parses
  as the other. A request the app does not know, or whose `v` is newer than the
  app's, gets no answer, which the helper reads as an app older than itself: a
  case of the same name may mean something else by then.
- **Requests open tabs, run commands, type at a prompt, create and remove
  worktrees, and change settings, in both builds.** Reversed 2026-10-10, so a
  user can script their start-up over many projects and an agent can drive a
  debug build. Cost: any process of the user's that can connect to the socket
  can run a command in a pane, outside any sandbox an agent runs in that lets it
  reach a Unix socket. The socket stays mode 0600, which is all that separates
  users.
- **Typing is keystrokes, not a paste**: a paste is bracketed for a prompt that
  asked, and zsh holds a bracketed newline in the line rather than running it.
  `panes paste` is the paste, for text meant to wait at the prompt.
- **A request goes to the helper's own build's socket, never the pane's
  `MULTISHELL_SOCKET`**, so a debug helper run in a release app's tab drives the
  debug app. `MULTISHELL_CONTROL_SOCKET`, for the tests, is read only in a debug
  build, so one left in a release shell's environment cannot turn its helper on
  another app.
- **A request is done as the menu item or click it stands for**, through the
  same model call, so a setting written from the command line repaints and
  refreshes as the Settings window's does. What a click would raise an alert
  over comes back as the refusal, in the alert's words, and no alert goes up, so
  none stands in the app after the command line has had them.
- **An agent named for a new tab or worktree is checked before anything opens.**
  The launch would otherwise open a plain shell in its place, so a script would
  read a shell as the agent and a retry would answer success.
- **Nothing a request does waits on a dialog.** A close, removal or quit over a
  working agent is refused unless `--force`: a dialog nobody at the command line
  sees would stand until someone clicks.
- **A removal forces the branch delete only with `--force-delete-branch`.** No
  alert's Force Deletion goes up for a request, and the worktree is gone by
  then, so a second request could not reach the branch. Reversed 2026-10-11 from
  `--force` doing both: getting past a working agent then also lost an unmerged
  branch's commits.
- **A helper that hangs up cancels its request**, so Ctrl-C on `worktrees add`
  stops the pre-create hook or git as the sheet's Cancel does. The helper shuts
  its writing half after the request, so EOF says nothing; macOS sets POLLHUP
  only once both halves are shut, so the reply polls for it every 250 ms.
  A Ctrl-C on `pr send` or `ci send` pastes nothing into the agent; the reads
  `pr send` began run on.
- **The app answers in data and the helper words it** (translation.md).
- **Whatever a command prints is JSON**, so a script reads every command one
  way; `--plain` exists only where a person reads text.
  `install-agent-hooks --print` is the one exception: it prints the agent's file
  as a write makes it, so `> ~/.codex/hooks.json` writes a working file.
- **`tabs list` and `tabs show` include file tabs.** Cost: a script reading
  panes off every tab filters on `kind` first.
- **A tab asked for in a worktree out of view opens there without switching to
  it**, so a script does not move the user's view.
- **A project or worktree is named on the command line by a short id** hashed
  from the path the model keys it by. Reversed 2026-10-10 from the path itself:
  the user wanted a path only where one is the input, and an id the lists print
  everywhere else. Nothing new is saved, so the id is the same every run. Cost:
  a moved folder gets a new id, as the model already makes it a new project; and
  two paths whose hashes meet would share one, the first listed answering, which
  at 32 bits a sidebar's few dozen never reach.
- **Global settings go through a key table, project settings through their
  JSON.** Each global has its own setter with side effects; a project's are one
  struct saved whole. Keys are the state file's, never renamed. The
  shared-settings trust answers are left out: only the app's own question may
  give them.
- **A global value the Settings window could not set is refused**, not stored or
  clamped. A clamped write answered done and read back as another number.
- **Waiting and following are polled from the helper**, so a long wait holds no
  connection open in the app and a helper killed mid-wait leaves nothing behind.
  Cost: a look every 250 ms for a wait, and each second for `debug samples` and
  `debug log` with `--follow`, as often as a sample lands, each a main-thread
  turn. A follower whose reader goes ends within the second, though it has
  nothing to print.
- **The helper ends by SIGPIPE, saying nothing, once nobody reads its output**,
  as `multishell help | head -1` leaves it and as any command ends. A shell
  under `pipefail` reads 141.
- **A wait with `--scrollback` reads the scrollback at its first look only**,
  then the screen. It can be many megabytes and is read on the main thread, so a
  full read each look would hold the window four times a second. Cost: a match
  that scrolls past a whole screen between two looks is missed, as it is for a
  wait without the flag.
- **A pane is read as the terminal holds it, not as drawn**, with its soft wraps
  joined, so a pane out of view reads as well as one on screen. The screen read
  is the live one, not the viewport, so a pane scrolled up still shows what
  comes in.
- **A screenshot is the app drawing itself, not a screen capture**, so it asks
  for no Screen Recording grant, and on macOS a window hidden or behind another
  is drawn all the same. The helper writes the PNG, so no request names a path
  the app writes to.
- **A reported state goes through the app's own handling of a hook's report**,
  so the answer says what the pane then shows. It is how the dots, banners and
  board are tested without an agent.
- **What is up on screen can be listed and dismissed**, each by its Cancel, so a
  script stalled behind a dialog nobody sees can clear it without a click. The
  New Worktree sheet is only closed: a create running may be a request's, not
  the sheet's. A dismissal is never a yes: a question is answered no, and the
  trust question is put off, recording nothing, so the next turn to the project
  asks again.
- **A menu item is chosen by its titles, as a click would**: a greyed-out item
  is refused rather than run, and every action a shortcut reaches is reachable
  without one. Cost: macOS adds View > Enter Full Screen itself, so no request
  finds it there; `window full-screen` is the command for it.
- **What a row or a tab shows is listed from the calls its views make**, so a
  test reads the values the screen draws, not a copy.
- **Every command naming a pane's agent names the one at its prompt**, as its
  mark does. Reading the agent the tab was opened as, `panes show` and
  `tabs list` missed a `claude` typed into a shell tab that `sidebar list` and
  `board list` showed.
- **`worktrees show` reads git before it answers**, since status is read only
  while the app is frontmost (worktrees/watching-and-status-reads.md), and a
  scripted copy usually is not.
- **A settings page and its scope go in one request**, so a refusal moves
  nothing.
- **`tabs find` answers with its count**, unlike `panes find`, whose search
  counts later: the app answers only once the tab's rows are in hand.
- **A file tab's arrows and find need the tab on screen.** A hidden tab lets its
  rows go, and its view is what steps, so a step would wait for a show and a
  count would be of nothing. A step is queued and answered at once, the view
  taking it on its next update. Rows not yet in hand are refused as not read,
  and the helper asks again for five seconds, each ask given the usual thirty:
  an ask cut short may still act in the app, and asking again would act twice. A
  tab drawn as a notice or an image has no arrows or bar, so it takes no step or
  find.
- **`files` acts on the panel on screen and names no worktree.** Its list is
  read only while it shows, so another worktree's would be of nothing read.
- **`review` takes `--worktree`**: its comments are kept on disk whatever the
  panel shows. `review add` still needs the file's tab shown, its quote coming
  from the tab's rows (files/review-comments.md).
- **`ui switcher` opens the quick switcher without Cmd+P's key-window check**: a
  request comes from no window. Cost: over a window that is not key, its field
  has no keyboard until a click.
- **`ui show pull-request` and `ci` take no `ui hide`**: the panel's own toggle
  shuts it.
- **A request drawn in the main window asks that it is open, not on screen**:
  the switcher and a panel page draw behind another window or in a minimized
  one, shown once it is back. File tab and Files panel requests also refuse a
  covered or minimized window, which reads no file tab or panel list
  (files/file-tabs.md, files/panel.md). A request's own words are checked before
  the window, so a bad one is named.
- **Moves and resizes go through the calls the drags make.** A share count that
  does not match the split or the groups is refused, where the tree's own guard
  would quietly keep the old shares, and so is a share leaving a pane narrower
  than a drag would. That length is known only on screen, from the panes'
  frames. Cost: shares for a tab or worktree out of view, or groups beside a
  file or All changes tab, are taken unchecked.
- **A panel's width is written beside the build's own state file**
  (develop/state-on-disk.md), so a scratch run never moves the installed app's
  edges. A width past what a drag reaches is refused; that reach is measured
  from the window, so with no window open every width is refused.
- **Fetch and Refresh answer once done; Auto Rename once started.** A script
  waits on the first two's reads; a rename runs an agent for seconds, and
  `sidebar list` says while it runs and how it ended.
- **`worktrees add` with no PROJECT_ID makes it in the project holding the
  folder it runs in**, refused where none holds it rather than adding one.
  Narrowed 2026-11-14 from ids only, so a shell function can make a worktree for
  a ticket from inside the repository. No typed path names a project; the id
  stays the only name.
- **`worktrees add --background` makes the worktree without selecting it.**
  Added 2026-11-14 so a script can make several at once without each pulling the
  view to itself.
- **`ci send` with nothing checked is told to show the page**, which reads its
  run's jobs only while shown; `pr send` reads checks and threads itself
  (services/send-feedback.md). `pr send` waits with no timeout, its answer
  coming once every checked check's log is read.
- **Given no worktree or tab, a command run in a pane acts on that pane's**:
  `review`, `pr send`, `ci send`, `ui show pull-request|ci` and `panes split`.
  Added 2026-11-29: an agent in a worktree out of view read the comments of the
  one in view, and its split split the user's tab. The helper asks the app where
  the pane is now, since a moved tab keeps its shells' environment; a pane the
  app does not hold, a release tab's under a debug helper, leaves the view's. A
  send's `--to` names the worktree in place of the calling pane, its recipient
  being in another. Cost: one more request before each such command.
- **A named tab is split where it is**, not shown first, and the new pane takes
  the keyboard only in the tab in view. Changed 2026-11-29: with the pane's own
  tab as the default, showing it first pulled the view to every agent that
  split. With no tab named the calling pane is split, not its tab's focused
  pane, which may be the user's. A split runs an agent or a command as
  `tabs open` does.
- **A pane's variables are named as the commands name what they hold**:
  `MULTISHELL_PANE_ID` and `MULTISHELL_WORKTREE_PATH`, renamed 2026-11-29 from
  `MULTISHELL_SESSION` and `MULTISHELL_WORKTREE`. The path shares its name with
  the variable an action and a hook read, so an action's wrapper keeps it at the
  hand-over. Cost: a user's script reading the old names stops finding them, and
  an installed OpenCode plugin is out of date in Settings > Agents until
  reinstalled.
- **A pane is also given `MULTISHELL_TAB_ID` and `MULTISHELL_WORKTREE_ID`.** A
  pane never changes tab, so the tab's holds. The worktree's goes stale when its
  tab moves, as the path, the port and the shell's own directory already do, so
  the commands' defaults ask the app for the pane's worktree instead of reading
  it. The tab is runtime only on the session, as the port is.
- **`help` bolds only on a terminal**, and never under `NO_COLOR` or a dumb
  `TERM`, so an agent piping it reads plain text. Its overview is an index; a
  command's help lists every form, then explains each. A usage error prints the
  command's forms alone, as the whole help buried the message.
- **`worktrees show` prints the port**, as a shell opened there now gets it, so
  an agent can reach another worktree's server. A shell opened before a change
  of start or size keeps its old one (worktrees/ports.md).

## Reviewed and left as is

### Asked both ways

- **The helper's parse helpers sit beside the command they parse**, each private
  to its command's file.
- **`projects fetch` and `refresh` run on after the helper hangs up**, as the
  menu's Fetch and Refresh do: neither holds a stopper to stop, and a fetch left
  to finish only brings the remote's refs up to date.
- **`ui show pull-request` and `ci` send `showServicePage`, not `showView`**:
  `showView` names a project, the only other view taking an id, and a page is a
  worktree's.
- **A step or find under another read of the tab is refused for the helper to
  ask again**, not waited on in the app: a wait would need ending on a close as
  well as a finish. Cost: up to fifty asks in the five seconds, and a read
  landing later is reported as still reading.
- **`tabs find --close` ends a find kept over a tab drawn as a notice**, though
  `tabs show` lists no bar there: the find would come back with the rows, and a
  refusal would leave no way to drop it.
- **A negative number before the options is a word for every command**, not only
  for shares: no option is spelled as a number, so `panes type P -1` types it
  rather than refusing an option that cannot exist.
- **Control's seven `*Order` types keep their names** (`NewTabOrder`,
  `SplitPaneOrder`, `WorktreeRemovalOrder` and the rest): they are what the
  command line orders, beside sequences named `*Order` elsewhere (review of
  2026-11-27). The family has held since b8f449ea; a rename reaches about fifty
  sites and every `order` binding, for a clash the folders already tell apart.
- **`ui show pull-request|ci` from a pane out of view selects the pane's
  worktree**, pulling the view to it: the CI page reads its run's jobs only
  while shown, and `ci send` after it sends the pane's worktree's failures.
- **The pane record no longer strips `MULTISHELL_SESSION` and
  `MULTISHELL_WORKTREE`** inherited from an older app's pane: only an older
  helper reads them, and it reports nothing to this app either way.
