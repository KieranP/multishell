# How the Rust app is put together

State belongs to the thing it describes. Each tab, pane, panel and window part
is a GPUI entity holding its own state, a few shared models hold what many read,
and no object holds everything. Docs/design says what each part does; this file
says where it lives.

## Shared models

App-wide entities, created at launch and reached through one GPUI global
(`AppState`) that holds their handles:

- **`Store`**: the persisted workspace (projects, worktrees, tabs, groups,
  settings), and nothing else. It is the only writer, so every change goes
  through its methods. It saves at every change, in order, off the main
  thread, as design/state-and-store.md says. It emits `StoreEvent`s that name
  what changed, so a subscriber redraws only for its own part.
- **`Hosts`**: one connection per machine projects live on, the in-process
  daemon for this one (design in rust-daemon/overview.md). The models below are
  the app's view of what each host's daemon reports, kept by subscription; the
  reading itself happens in the daemon.
- **`Repositories`**: what git says about each project and worktree: status,
  line counts, merge verdicts, default-branch scans, last commits, missing
  projects (design/worktrees/, design/merged-branch.md). The daemon owns the
  watcher and the paced reads.
- **`Sessions`**: every terminal session's state dot, reported agents and
  workers, titles and notifications (design/terminals/sessions.md,
  design/agents/), and the reconcile against the store. The daemon owns the ptys
  and the helper's socket, and forwards to the app the requests only a window
  can answer.
- **`Services`**: pull requests and CI per project (design/services/).
- **`Environment`**: per host, the captured login shell environment, the git and
  tool lookups, and agent, shell and editor detection.
- **`Themes`**: the theme catalogue and the active theme, with their reload.

## Views

- **`Workspace`** is the main window's root. It holds the sidebar, the worktree
  in view, the panel, and a modal layer for the quick switcher and dialogs, as
  Zed's workspace holds its modals.
- **`Sidebar`**: projects, worktrees, pane rows, the filter. Filter text,
  collapsed sections and drags live here, since nothing else reads them.
- **`WorktreeView`**, one per worktree shown: its `PaneGroup` tree of tabs,
  groups and splits (design/tabs-and-groups/), and whatever covers the detail.
- **Tabs** are entities by kind: `TerminalTab` (its panes and their find bars),
  `FileTab` (reading, scroll, find, change steps, review composer),
  and `AllChangesTab` (reading, collapsed files, opened folds, top file). A
  `FileTab` showing its Rendered side holds a `RenderedPage`. A tab's state is a
  field of its entity and drops with the tab, with no clean-up to forget.
- **`FilesPanel`**, one for the window: the Files, Changes and Search pages,
  then Review, PR and CI. It keeps each worktree's opened folders, filter and
  search for the run, and only the worktree in view's listing.
- **`QuickSwitcher`**, **`AgentsDashboard`**, **`DebugTools`** and each dialog
  are views in the modal layer or the detail cover.
- **`SettingsWindow`** is the second window's root, with its location and
  search.

## Rules

- **Decisions are plain functions over plain values**, in the feature's module,
  tested without a window: what a row shows, which tab a close selects, what a
  drop does. A view calls them and renders the answer.
- **An entity owns its state, and others ask through its methods**, never by
  reaching into its fields. Cross-entity reactions go through `cx.subscribe` and
  `cx.observe`, not callbacks stored on a model.
- **Live things follow the store.** A store change emits an event. `Sessions`
  and the views reconcile live surfaces and entities to the store, with one path
  for open, close, removal, exit and relaunch. The workspace reconciles when the
  store's global changes, never in `render`: a hidden macOS window draws only
  for a screenshot, so settling in `render` left it behind Linux's.
- **Async work runs on tokio** through the bridge in `async_bridge`, and comes
  back to an entity through `cx.spawn` / `WeakEntity::update`. A coalesced or
  paced read is a `Task` held in the entity's field. Replacing that field drops
  the task.
- **Keyboard commands are GPUI actions**, with key bindings built from the
  defaults and the user's overrides (design/shortcuts.md). Menus are built from
  the same actions.
- **The desktop goes through `platform`**: notifications, the dock or taskbar
  badge, opening URLs and files, the Trash, secure input. A `Platform` trait
  exists so tests use a fake that opens nothing.
- **Tests** use `gpui::TestAppContext` for an entity's behaviour, and plain
  `#[test]`s for decisions. A test of the store, git or sessions runs against a
  scratch directory and a real git.

## Modules

`crates/multishell/src/`: `app` (startup, `AppState`, menus, actions), `store`,
`hosts`, `sessions`, `terminal`, `workspace`, `sidebar`, `tabs`, `files` (file,
All changes and rendered tabs), `panel`, `review`, `quick_switcher`, `board`,
`settings`, `dialogs`, `theme`, `debug`, `platform`, `words`, `async_bridge`.
`crates/multishell-daemon/src/`: `protocol`, `connection`, `pty`, `sessions`,
`git`, `file_reading`, `agents`, `hooks`, `services`, `socket`, `environment`. A
module grows submodules by concern.
