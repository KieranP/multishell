# Layout, layering and style

This file says which crate and module a piece of code goes in, and why.
app-architecture.md says where the app keeps its state.

## Which crate

**A crate marks a boundary the compiler is to hold**, such as controls that know
no feature. It buys little build time: a one-line edit to the app builds in 3.5
to 3.7 s with the first crate split off it, and in 3.6 to 4.1 s without.
Everything else is a module.

- **`multishell-core` is what a state file says**: the saved workspace, the one
  store that changes it, settings, and the catalogues of agents, editors and
  shells. The process's log is there too, since every crate may write to it, and
  the sizes, rules and colours the window's terminal and the daemon's copy must
  agree on. It starts no program and knows no window, so the daemon, the helper
  and the app can all link it.
- **`multishell-daemon` is what must happen on a worktree's own machine.** It
  links no GPUI, or a remote host with no display could not run it, and neither
  does the helper, which an agent's hooks run on every event. The app's end of
  the protocol, `client` and `remote_host`, is here too, so both ends change
  together.
- **`multishell-services` is all that knows how to run `gh` and `circleci`**:
  their reads, pages, writes and stand-in. Only the app links it, so no host can
  run either, which a test in `multishell-packaging` holds. What only a checkout
  can say of its repository is the daemon's `repository_facts`.
- **`multishell-git` is what is asked of git** and how its answers read. The
  wire carries its types, so it knows neither the protocol nor the daemon: it
  returns what git said, and the caller tells it which git to run and with which
  variables. A read of git belongs here; the daemon runs git itself only in
  making, updating and removing a worktree. Its scratch repositories are behind
  its `test-support` feature.
- **`multishell-subprocess` runs a program someone else wrote** and tells how it
  ended. It does not know what for: which program, its words and its time limit
  come from the caller.
- **`multishell-cli` is the `multishell` command**, built as `multishell-cli`
  because it and the app's `Multishell` would be one file on a case-insensitive
  disk. It links the daemon for the wire types and to run it on a remote host.
- **`multishell` is everything a person sees.** A value a view decides with,
  such as which rows a board shows, is in this crate too, beside its view.
- **`multishell-ui` is the window's controls and what they are drawn with**, and
  no feature of the app, which the compiler holds it to: a feature hands it
  plain values, such as the glyph a picker opens on. A control's words come from
  the app too, which has the catalogue: with the control, or once at launch in
  `ControlWords` for those that never differ. What only a test reads of a window
  is behind its `test-support` feature, which only a dev-dependency turns on.
- **`multishell-terminal` draws a terminal and knows no session.** The app's
  `terminal` module ties a pane to its session, host, tab, alerts and menus, and
  hands over the output, colours and font. Its loop over every cell stays in one
  crate, so the compiler can inline it.
- **`multishell-platform` is what the desktop is asked for past GPUI**, macOS
  and Linux behind one signature, with what the debug tools read of the app's
  own processes. It holds no wording and writes no log: an error is returned, or
  goes to the `Logger` a call takes where it comes later. It links GPUI, so what
  the daemon needs of a process is in `multishell-subprocess` instead. The
  window's `unsafe` is here, less the rendered page's, and the app's own crate
  forbids it. Its `test-support` feature swaps the desktop for stand-ins that
  record what they are asked, so no test opens, quits or moves anything real.
- **`multishell-highlight` and `multishell-webview` stand apart** so an edit to
  the app rebuilds neither the 33 C grammars nor the rendered page's code.
- **`multishell-webview` alone may fetch from the network itself.** Any other
  read of a service goes through that service's own tool.
- **`multishell-packaging` and `multishell-test-support` never ship.** The first
  collects the licences and tests the build scripts, the second holds what the
  suites share.
- **A dependency points one way**: core and `multishell-subprocess`, neither of
  which knows the other, then `multishell-git`, then the daemon. Above it are
  the helper, and `multishell-services` with the app on top. `multishell-ui` is
  below the app and knows core but not the daemon. `multishell-platform` is
  below them both and knows only the rendered page and `multishell-subprocess`,
  for the variables no program is to be given. `multishell-terminal` is below
  the app, on core, `multishell-ui` and `multishell-platform`; only its tests
  know the daemon. The highlighter is below the rendered page and the app, and
  neither it nor the page knows core or the daemon.

A crate may use any crate its arrows lead to, not the next one alone. The source
is `diagrams/crates.d2`; data-flow.md says how to render it.

![The crates](diagrams/crates.svg)

## Which module

- **A folder is named for what its files are**, not for who calls them. A helper
  with one caller stays with its kind.
- **Everything about a program someone else wrote sits in one place a side**:
  its catalogue row in core, what the daemon does with it in the module for that
  job, such as `agent_hooks` or `editor_detection`. A service's tool has
  `multishell-services` in place of the daemon.
- **What two parts of the window draw is a component** in `multishell-ui`'s
  `components`. One that needs a feature's types stays with that feature, as
  `git_state`'s line counts do.
- **A page of settings is built from `components/settings_style`**, whose
  colours are the system's light or dark. Everything in the workspace window,
  its sheets included, takes the controls beside that folder, most of them in
  the theme's colours. Both sets have a form, a switch and a pop-up, which
  differ in size and colour on purpose, so they are never merged. A part that
  knows a setting's global and its override stays in the app's `settings`, as
  `override_table.rs` does.
- **Everything about tabs is under `tabs`, `terminal` or `files`, and the Files
  panel under `files_panel`.** The app keeps the pull request and CI pages'
  readings in its own `services`, since the sidebar reads them too.
- **The helper's requests are answered under `window_requests`**, a file a
  command group, so the words of the command line and their answers are found by
  the same name.
- **A size more than one feature uses is in `multishell-ui`'s `metrics.rs`**,
  scaled from the user's UI font size. One feature's own stays in its folder.

## Layering rules

- **A view changes the workspace through `workspace_state::change`**, never the
  store directly: that call has every change saved, and keeps the saves in
  order.
- **A view never runs git or starts a program.** It asks the host's daemon
  through its client, even for this machine, or the feature would work on local
  projects only.
- **The desktop goes through `multishell-platform`**, so each call has one place
  for its Linux half and for the fake a test needs.
- **No user-visible literal outside the catalogue**,
  `crates/multishell/locales/en/multishell.ftl` (design/translation.md). The
  daemon and core answer with data, which the app or the helper words.
- **A `pub` item is a promise to another crate.** Start private, then
  `pub(super)` or `pub(crate)`.

## Style

- **`cargo fmt` with no settings of ours.**
  build/compiler-and-lint-strictness.md has the lints and unsafe-code.md the one
  exception to them.
- **A module holds one concern**, named for its main type or job. It is `foo.rs`
  beside a `foo/` folder, never `mod.rs`.
- **A value that cannot be missing is typed so**, or let-else returns. A lock
  takes its poisoned guard, since nothing here may panic over one.
- **Errors are typed**, one `thiserror` type per failure a caller tells apart.
  `Display` is the log's form; what the user sees comes from the catalogue.
- **A path is a `PathBuf` and a time span a `Duration`.** `url::Url` is only for
  real URLs. A worktree's and a project's folder are `WorktreeId` and
  `ProjectId`, equal however the folder was spelled. The daemon's wire carries
  plain paths, so the app converts as an event arrives.
- **An OS branch goes where macos-and-linux.md says.**
- **Markdown is wrapped at 80 columns**, a table row aside.
