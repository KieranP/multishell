# How the app is put together

State belongs to the thing it describes. Each tab area, pane, panel and file tab
is a GPUI entity holding its own state, what many parts read is a GPUI global of
its own, and no object holds everything. docs/design says what each part does;
this file says where state lives and who may change it.

## What many parts read

- **`WorkspaceState` is the saved workspace**: projects, worktrees, tabs, groups
  and settings, and nothing else. `workspace_state::change` is the only way to
  change it. It saves once the changes pause, in order and off the main thread
  (design/state-and-store.md).
- **`Hosts` is one connection per machine projects live on**, the in-process
  daemon for this one (daemon/overview.md). Everything the app knows of a
  worktree's files, git or sessions came through one of them, so a remote
  project needs no code of its own in a view.
- **What a host reports is kept in a global for its subject**: `GitState`,
  `AgentActivity`, `SharedSettings`, `KnownHostTools`. The reading, its pace and
  its rules are the daemon's, and the app draws the answer.
- **`Services` holds pull requests and CI for every project**, which
  `multishell-services` reads in the app's own process (services.md).
- **A global is one subject**, since everything watching it wakes on each write.
  That is why `ShownCover`, what stands in for a worktree's tabs, is apart from
  the rest.

## Views

- **`Workspace` is the main window's root.** It holds the sidebar, a tab area
  for each worktree seen this run, the Files panel, and the sheet or the quick
  switcher over them. Settings is a second window with a root of its own.
- **A worktree's tab area outlives its turn on screen.** It goes only when the
  worktree leaves the store, so its shells and scroll places are there on the
  way back.
- **A tab's state is a field of its entity** and drops with it, with no clean-up
  to forget.
- **Filters, open folders and drags live in the view that shows them**, as
  nothing else reads them, and last for the run.

## Rules

- **Decisions are plain functions over plain values**, in the feature's module,
  tested without a window: what a row shows, which tab a close selects, what a
  drop does. A view calls them and renders the answer.
- **An entity owns its state, and others ask through its methods.** A reaction
  across entities goes through `cx.subscribe` and `cx.observe_global`, not a
  callback stored on a model.
- **Live things follow the store.** A change to the workspace has `Workspace`
  settle its areas and panes against it, so a close, a removal, an exit and a
  relaunch take one path. It settles when the store's global changes, never in
  `render`: a hidden macOS window draws only for a screenshot, so settling there
  left it behind Linux's.
- **The daemon's tasks run on tokio, the app's on GPUI's executor.** A host's
  client awaits only channels, so a view awaits it through `cx.spawn` with no
  bridge. Nothing blocks a runtime thread: blocking work goes to
  `on_blocking_thread` in the daemon and to `background_spawn` in the app.
- **A read that may be replaced is a `Task` in its entity's field.** Replacing
  the field drops it, and an answer that comes late is for nobody.
- **Time a user is shown, or a read is paced by, is a `ContinuousInstant`**, in
  the app and the daemon. `Instant` stops while the machine sleeps, so an agent
  left waiting overnight read `5m`. Timeouts, settles and animation keep
  `Instant`. A `ContinuousInstant` never leaves its machine: a summary carries
  ages. Tokio's and GPUI's timers stop too, and nothing wakes the daemon as the
  machine does, so work due in a sleep starts at the next timer that runs
  anyway, the git watch's five-second tick for a status read.
- **Keyboard commands are GPUI actions**, bound from the defaults and the user's
  changes (design/shortcuts.md). The menus and the command line run the same
  ones.
- **The desktop goes through `multishell-platform`**: banners and their
  permission, the Dock badge, opening a URL or a file, secure input. A test
  build of each call records what it would have opened.
