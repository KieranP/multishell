# The command line's requests

What `multishell` commands ask of the running app, and how it answers. The
"helper" is the `multishell` program; a "request" is what it sends.

- **The command line's requests share the reports' socket.** A second socket
  would need its own claim, and its name would eat into the `sun_path` budget a
  worktree's variant already spends (develop/state-on-disk.md).
- **A request and a report differ in shape**, so neither parses as the other.
- **A request the app does not know, or whose `v` is newer than the app's, gets
  no answer.** The helper takes that to mean the app is older than itself. A
  newer request of a known name is not tried, as the name may mean something
  else by then.
- **Requests open tabs, run commands, type at a prompt, create and remove
  worktrees, and change settings, in a release build too**, so a user can script
  their start-up over many projects and an agent can drive a debug build. Cost:
  any process of the user's that can connect to the socket can run a command in
  a pane, which is outside the sandbox of an agent that may reach Unix sockets.
  Mode 0600 on the socket keeps other users out, and nothing else does.
- **`panes type` sends keystrokes, not a paste**: zsh holds a pasted newline in
  the line rather than running it. `panes paste` is the paste, for text meant to
  wait at the prompt.
- **A request goes to the helper's own build's socket, never the pane's
  `MULTISHELL_SOCKET`**, so a debug helper run in a release app's tab drives the
  debug app. `MULTISHELL_CONTROL_SOCKET`, for the tests, is read only in a debug
  build, so one left in a release shell's environment cannot turn its helper on
  another app.
- **A request does what its menu item or click does**, so a setting written from
  the command line takes effect at once, as the Settings window's does. Where a
  click would raise an alert, the request is refused in the alert's words and no
  alert goes up.
- **An agent named for a new tab or worktree is checked before anything opens**,
  or a script asking for an agent not installed would get a plain shell and take
  it for the agent.
- **Nothing a request does waits on a dialog**, which would stand until someone
  at the screen clicks. A close, removal or quit over a working agent is refused
  unless `--force`. A quit counts this machine's agents alone, as the app's own
  question does: those on another host outlive the app.
- **A removal forces the branch delete only with `--force-delete-branch`.** With
  `--force` doing both, getting past a working agent would also lose an unmerged
  branch's commits. The flag goes with the removal because the worktree is gone
  by the time git refuses, so a second request could not reach the branch.
- **A helper that hangs up cancels its request**, so Ctrl-C on `worktrees add`
  stops the pre-create hook or git as the sheet's Cancel does. A Ctrl-C on
  `pr send` or `ci send` pastes nothing into the agent, though the reads
  `pr send` began run on.
- **The app answers in data and the helper words it** (translation.md).
- **Whatever a command prints is JSON**, so a script reads every command one
  way; `--plain` exists only where a person reads text.
  `install-agent-hooks --print` is the one exception: it prints the agent's file
  as a write makes it, so `> ~/.codex/hooks.json` writes a working file.
- **`tabs list` and `tabs show` include file tabs.** Cost: a script that reads
  panes off every tab has to check `kind` first.
- **A tab asked for in a worktree out of view opens there without switching to
  it**, so a script does not move the user's view.
- **A project or worktree is named by a short id the lists print**, hashed from
  its path; a path is typed only where a path is the input. The id is the same
  every run with nothing saved for it. Cost: a moved folder gets a new id, as it
  is a new project to the app too. Two paths whose 32-bit hashes meet would
  share an id, which a sidebar of a few dozen will not reach.
- **Settings keys are the state file's, and are never renamed.** The answers to
  the shared-settings trust question cannot be set: only the app's own question
  may give them.
- **A global value the Settings window could not set is refused**, not clamped:
  a clamped write would answer done and read back as another number.
- **Waiting and following are polled from the helper**, so a long wait holds no
  connection open and a helper killed mid-wait leaves nothing behind in the app.
  Cost: work on the app's main thread every 250 ms for a wait, and every second
  for `debug samples` and `debug log` with `--follow`.
- **`quit` succeeds only where nobody listens on the socket**, before or after
  asking. A socket it may not reach, as in an agent's sandbox, is a failure: the
  app may still be up behind it. `open` fails there too, not starting a second.
- **`--follow` carries on over a restart of the app**, printing the new app's
  records from its first.
- **The helper ends silently by SIGPIPE once nobody reads its output**, as any
  command does under `multishell help | head -1`. A shell with `pipefail`
  reads 141.
- **A wait with `--scrollback` reads the scrollback at its first look only**,
  then the screen. Scrollback can be many megabytes and is read on the main
  thread, so reading it all at each look would stall the window four times a
  second. Cost: a match that scrolls past a whole screen between two looks is
  missed, as it is for a wait without the flag.
- **A pane is read as the terminal holds it, not as drawn**, with lines the
  screen wrapped joined again, so a pane out of view reads as well as one on
  screen. A pane scrolled up still reads its newest screen, not the part shown.
- **A screenshot is the app drawing itself, not a screen capture**, so it asks
  for no Screen Recording grant, and on macOS a window hidden or behind another
  is drawn all the same. The helper writes the PNG, so no request names a path
  the app writes to.
- **A reported state goes through the app's own handling of a hook's report**,
  so the answer says what the pane then shows. It is how the dots, banners and
  board are tested without an agent.
- **Whatever dialog or sheet is up can be listed and dismissed**, so a script
  stuck behind one nobody sees can clear it without a click. Dismissing is
  Cancel, never a yes: a question is answered no. The trust question is put off
  and records nothing, so it is asked again at the next turn to the project. The
  New Worktree sheet is only closed, and a create under way goes on: it may be
  another request's.
- **A menu item is chosen by its titles, as a click would**: a greyed-out item
  is refused rather than run. So every command a shortcut reaches can be reached
  without the shortcut. Cost: macOS adds View > Enter Full Screen itself, so
  `ui menu` does not find it; `window full-screen` is the command for it.
- **What a row or a tab shows is listed from the values its view draws**, not
  from a copy, so a test reads what is on screen.
- **Every command naming a pane's agent names the one at its prompt**, as its
  mark does, not the one the tab was opened as: a `claude` typed into a shell
  tab counts.
- **`worktrees show` reads git before it answers**, since status is read only
  while the app is frontmost (worktrees/watching-and-status-reads.md), and a
  scripted copy usually is not.
- **A settings page and its scope go in one request**, so a refusal moves
  nothing.
- **`tabs step` and `tabs find` need the tab on screen**: a hidden file tab
  drops its lines, so there is nothing to step through or count. A tab drawn as
  a notice or an image has no arrows and no find bar, so it takes neither.
- **Where the file is still being read, the helper asks again for five
  seconds**, letting each ask run its full thirty: one cut short may still act
  in the app, and asking again would act twice. Without git to read the file it
  is refused at once, as waiting would bring nothing.
- **`files` acts on the panel on screen and takes no worktree.** The panel's
  list is read only while it shows, so another worktree has none to answer with.
- **`review` takes `--worktree`**: comments are kept on disk whatever the panel
  shows. `review add` still needs the file's tab shown, as the lines it quotes
  come from there (files/review-comments.md).
- **`ui switcher` opens the quick switcher though the window may not have the
  keyboard**, as a request comes from no window. Cost: its field then takes no
  typing until a click. A command the menu would refuse is refused with the
  switcher left up, for the script to choose again.
- **The worktree in view is the selected one**, even while its stage's pane
  covers its tabs, and none while the Agents Dashboard or Debug Info covers
  them. Every listing's `isInView`, and a command naming no worktree, go by it.
- **`ui hide` does not take `pull-request` or `ci`**: the panel's own toggle
  shuts it.
- **Showing the switcher or a panel page needs the main window open, not in
  front**: they draw behind another window or in a minimized one, and are there
  once it is back. File tab and Files panel requests do refuse a covered or
  minimized window, which reads no files (files/file-tabs.md, files/panel.md).
- **A share count that does not match the split or the groups is refused**, and
  so is a share that would make a pane narrower than a drag could. Cost: a
  pane's size is known only on screen, so shares for a tab or worktree out of
  view, or for groups beside a file or All changes tab, are taken unchecked.
- **A debug build's panel widths are its own**, kept beside its state file, so a
  scratch run never moves the installed app's edges (develop/state-on-disk.md).
  A width past what a drag reaches is refused. That reach is measured from the
  window, so with no window open every width is refused.
- **`projects fetch` and `refresh` answer once done, `worktrees auto-rename`
  once started.** A script waits on what the first two read; a rename runs an
  agent for seconds, and `sidebar list` says while it runs and how it ended.
- **`worktrees add` with no PROJECT_ID uses the project holding the folder it
  runs in**, so a shell function can make a worktree for a ticket from inside
  the repository. Where no project holds it, it is refused rather than added.
  Links are followed, as a shell's folder is the real one where the project was
  added through a link.
- **`worktrees add --background` makes the worktree without selecting it**, so a
  script can make several at once and none pulls the view to itself.
- **`ci send` with nothing checked says to show the page first**, as the page
  reads its run's jobs only while shown. `pr send` reads checks and threads
  itself (services/send-feedback.md), and waits with no time limit until every
  checked check's log is read.
- **Given no worktree or tab, a command run in a pane acts on that pane's**:
  `review`, `pr send`, `ci send`, `ui show pull-request|ci` and `panes split`.
  Acting on the view instead, an agent in a worktree out of view would read
  another's comments and split the user's tab. The helper asks the app where the
  pane is now, since a tab moved to another worktree keeps its old environment.
  Cost: one more request before each such command. A pane the app does not hold,
  such as a release tab's under a debug helper, falls back to the view.
- **A send's `--to` decides the worktree**, not the calling pane, as the pane it
  names may be in another.
- **A named tab is split where it is**, not shown first, and the new pane takes
  the keyboard only in the tab in view. Showing it would pull the user's view to
  every agent that split. With no tab named the calling pane is split, not its
  tab's focused pane, which may be the user's.
- **`MULTISHELL_WORKTREE_ID`, the path and the port in a pane's environment go
  stale when its tab moves to another worktree**, as the shell's own directory
  does. So the commands ask the app for the pane's worktree rather than read the
  variable. The pane's and the tab's ids never change.
- **`help` bolds only on a terminal**, and never under `NO_COLOR` or a dumb
  `TERM`, so an agent piping it reads plain text. A usage error prints only the
  command's forms, as the whole help would bury the message, and only the
  subcommand's own where its words are wrong: an agent that put the options
  first is told where they go.
- **An option takes its value as the next word or joined to it, `--lines=40`**,
  as most tools do. The first `=` splits the two, so a value may hold more of
  them, and `--message=` gives an empty one. A flag given a value is refused,
  not read as on. Of an option given twice the last counts.
- **`worktrees show` prints the port a shell opened there now gets**, so an
  agent can reach another worktree's server. A shell opened before a change of
  start or size keeps its old one (worktrees/ports.md).

## Reviewed and left as is

### Asked both ways

- **The helper's parse functions sit beside the command they parse**, each
  private to its command's file.
- **`projects fetch` and `refresh` run on after the helper hangs up**, as the
  menu's Fetch and Refresh cannot be stopped either, and a fetch left to finish
  only brings the remote's refs up to date.
- **`ui show pull-request` and `ci` have a request of their own,
  `showServicePage`**, rather than going through `showView`: the id `showView`
  takes is a project's, and a page is a worktree's.
- **A step or find on a file still being read is refused for the helper to ask
  again**, not waited on in the app, where a wait would have to end on a close
  as well as a finish. Cost: up to fifty asks in the five seconds, and a read
  that takes longer is reported as still reading.
- **`tabs find --close` ends a find kept over a tab drawn as a notice**, though
  `tabs show` lists no bar there: the find would come back with the rows, and a
  refusal would leave no way to drop it.
- **A negative number before the options is a word for every command**, not only
  for shares: no option is spelled as a number, so `panes type P -1` types it
  rather than refusing an option that cannot exist.
- **The `*Order` types in `control/` keep their names** (`NewTabOrder`,
  `SplitPaneOrder`, `WorktreeRemovalOrder` and the rest), though elsewhere an
  `*Order` is a sequence: these are what the command line orders, and a rename
  would touch about fifty places for a clash the folders already tell apart.
- **`ui show pull-request|ci` from a pane out of view selects the pane's
  worktree**, pulling the view to it: the CI page reads its run's jobs only
  while shown, and `ci send` after it sends the pane's worktree's failures.
