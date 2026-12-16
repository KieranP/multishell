# Layout, layering and style

rust-port.md lists the crates and the coding conventions, and
rust-app-architecture.md says where the app keeps its state. This file says
which crate and module a piece of code goes in, and why.

## Which crate

- **`multishell-core` is what a state file says**: the saved workspace, the one
  store that changes it, settings, and the catalogues of agents, editors and
  shells. It starts no program and knows no window, so the daemon, the helper
  and the app can all link it.
- **`multishell-daemon` is what must happen on a worktree's own machine.** It
  links no GPUI, or a remote host with no display could not run it.
- **`multishell-cli` is the `multishell` command**, built as `multishell-cli`
  because it and the app's `Multishell` would be one file on a case-insensitive
  disk. It links the daemon for the wire types and to run it on a remote host.
- **`multishell` is everything a person sees.** A value a view decides with,
  such as which rows a board shows, is in this crate too, beside its view.
- **`multishell-highlight` and `multishell-rendered-page` stand apart** so an
  edit to the app rebuilds neither the grammars nor the page renderer.
- **`multishell-rendered-page` alone may fetch from the network itself.** Any
  other read of a service goes through that service's own tool.
- **`multishell-packaging` and `multishell-test-support` never ship.** The first
  collects the licences and tests the build scripts, the second holds what the
  suites share.
- **A dependency points one way**: core, then the daemon, then the helper and
  the app. The highlighter is below the rendered page and the app, and neither
  it nor the page knows core or the daemon.

## Which module

- **A folder is named for what its files are**, not for who calls them. A helper
  with one caller stays with its kind.
- **Everything about a program someone else wrote sits in one place a side**:
  its catalogue row in core, what the daemon does with it in the module for that
  job, such as `agent_hooks`, `service_tools` or `editor_detection`.
- **What two parts of the window draw is a component** in the app's
  `components`. A control in there knows no feature.
- **Everything about tabs is under `tabs`, `terminal` or `files`, and the Files
  panel under `files_panel`.** The pull request and CI pages' readings are in
  `services`, since the sidebar reads them too.
- **The helper's requests are answered under `window_requests`**, a file a
  command group, so the words of the command line and their answers are found by
  the same name.
- **A size more than one view uses is in `metrics.rs`**, scaled from the user's
  UI font size.

## Layering rules

- **A view changes the workspace through `workspace_state::change`**, never the
  store directly: that call saves after every change and keeps the saves in
  order.
- **A view never runs git or starts a program.** It asks the host's daemon
  through its client, even for this machine, or the feature would work on local
  projects only.
- **The desktop goes through `platform`**, so each call has one place for its
  Linux half and for the fake a test needs.
- **No user-visible literal outside the catalogue**,
  `crates/multishell/locales/en/multishell.ftl` (design/translation.md). The
  daemon and core answer with data, which the app or the helper words.
- **A `pub` item is a promise to another crate.** Start private, then
  `pub(super)` or `pub(crate)`.

## Style

- **`cargo fmt` with no settings of ours.**
  build/compiler-and-lint-strictness.md has the lints.
- **Markdown is wrapped at 80 columns**, a table row aside.
