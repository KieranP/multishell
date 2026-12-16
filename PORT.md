# Picking up the Rust rewrite

Read this first when resuming the port. It says what done means, how the work is
run, what has been decided and where everything is. TODO.md says what is done
and what is left, and `git log` what each commit changed.

## The goal

The Rust port is complete when:

- No Swift is left.
- `make lint` and `make test` pass on macOS and on Linux.
- Every test behaviour on `main` and every rule in `Docs/design` is ported, or
  has a recorded reason it no longer applies.
- The `multishell` helper speaks the same socket protocol.
- State files the Swift app wrote load unchanged.
- The Makefile builds a macOS `.app` and a Linux binary.
- The GPUI app runs on macOS and Linux with the Swift app's full UI and
  features.

The last point is proven by `multishell` screenshots of the same scratch state,
in every theme, light and dark. They cover the sidebar; terminal, file, All
changes and rendered tabs; groups and splits; every panel page; the quick
switcher; the Agents Dashboard; the settings pages; dialogs; and Debug Info.
Each Rust screenshot matches the Swift app's side by side in layout, sizes,
colours, fonts and text. Every difference is fixed or recorded with a reason,
and the Linux screenshots match the macOS ones.

Beyond the Swift app, the port adds remote hosts: agents and worktrees on other
machines, reached over ssh through a daemon, with the whole app working on them
(Docs/develop/rust-daemon/overview.md).

## Where the port stands

As of 2026-12-17, steps 1, 2, 4 to 11, 13, 15, 17, 20 and 21 of TODO.md's 23 are
done. What is open:

- **3. Terminals**: the main screen, scrollback and images kept across a
  reattach, and the Ghostty settings not acted on yet.
- **12. File tabs**: rendered Markdown and SVG tabs (12h). The page's HTML and
  the fetching of its remote images are in; nothing draws it yet.
- **14. Services**: reads, row marks, Create Pull Request and the pull request
  page with its checks, review threads and merging are in, and the CI page with
  its latest run and what its failed jobs reported. The helper shows both pages
  and can stand in for `gh` and `circleci`. Earlier runs and sending feedback to
  an agent, from the app or the helper, are not.
- **16. Settings**: sizes, fonts and alignment.
- **18. Debug tools**: the switch and the sampler are in. The logs, Debug Info,
  quick stats and the helper's `debug` commands are not.
- **19. Packaging**: the banner's sound and click in the signed app.
- **22. Final comparison** and **23. Docs**. The parity sweep (22e) has read the
  whole Swift app four times, and its findings are being fixed.

Step 14 comes first, as the owner asked on 2026-12-17: the rest of 14f, then
14g with what is left of 14h. Everything else is paused until it is done.

Work in progress is in worktrees under `.claude/worktrees/` of the main
checkout, each on a `port-*` branch, with its uncommitted changes there. Before
starting an item, check that none of them holds it:

| Worktree         | Holds                                                        |
| ---------------- | ------------------------------------------------------------ |
| `steps-5-to-11`  | 14g on the pull request page, in progress                    |
| `ci-page`        | 14f's earlier runs, in progress                              |
| `step-3`         | paused, nothing uncommitted; next, 3m and 3n                 |
| `rendered-pages` | paused, nothing uncommitted; next, drawing 12h               |
| `step-12`        | paused with 18c half made; then 18d to 18f                   |
| `parity`         | paused with 16n half made; then the board and notifications  |
| `parity-2`       | paused, nothing uncommitted; next, 22e's wording and dialogs |
| `files-parity`   | paused, nothing uncommitted; next, 22e's file tabs           |
| `step-2`         | paused with 22e's tabs, panes and header half made           |
| `step-16`        | paused, nothing uncommitted; next, 22e's helper and shell    |
| `linux-check`    | a checkout of `rust` for Linux runs, never edited            |

## What binds and what does not

The app is written fresh, as an idiomatic Rust GUI application. The Swift app is
a reference for what the program does, never for how it was built. Its
structure, its one AppModel, its file and type layout, and the engineering
choices in Docs/design are all open. What binds is what a user sees and does,
Swift state files loading, and the socket protocol.

## How the work runs

- **In small vertical slices, each working before the next.** The order is in
  TODO.md and may be changed when a better order shows, especially where one
  step relies on another. A slice is done when it runs on macOS and Linux, lint
  and tests pass on both, and its views have been compared with the Swift
  baseline.
- **Commit each slice before starting the next**, on this branch, with a subject
  tag (`[Feature]`, `[Bugfix]`, `[Refinement]`, `[Performance]` or `[Docs]`).
  Stage only the slice's own files, as other agents may have work in progress in
  the tree. Check the staged tree on its own before committing: export it with
  `git checkout-index -a --prefix=<scratch>/`, copy `Cargo.lock` in, and run
  `make lint` and `make test` there. Cargo prunes the lockfile to what the
  commit uses; stage that one. `cp -cR` clones an agent's warm `target/` folders
  into the export, so its checks take minutes, not a cold build.
- **One agent per sub-step.** Plan a step up front as TODO.md's sub-steps (12a,
  12b, ...), then brief one agent with one sub-step, check and commit it, and
  brief the next. A whole step for one agent ran close to an hour and lost its
  checkpoint if stopped. The lead reviews, checks both platforms and commits.
  Agents never `git add`, commit or stash.
- **Parallel features run in their own git worktrees**, so one agent's half-made
  code never breaks another's build. The lead commits each on its worktree
  branch, runs Linux on it, and merges it into this branch, resolving the shared
  files (`app.rs`, the `.ftl` catalogue, the helper's request types) by hand.
- **Each worktree builds in its own `<tree>/target`**, never a shared
  `CARGO_TARGET_DIR`. Cargo names a workspace crate's artefacts alike in every
  worktree and judges freshness by file times, so a shared cache passed one
  tree's build off as another's, and the test sandbox only writes under
  `<tree>/target`. Seed it with `cp -cR` of the main tree's cache, then delete
  its `debug/incremental` and `debug/.fingerprint/multishell*`.
- **Make an agent's worktree from this branch yourself** with
  `git worktree add -b <branch> <path> rust`: the Agent tool's own worktrees
  start from `main`, which is the Swift app.
- **One build at a time on this Mac**, agents' and the container's included. It
  has 18 GB, and seven agents compiling at once used it all.
- **Linux runs one container at a time**, in Apple's `container` (run
  `container system start` after a reboot). Each run is its own VM with 8 GB;
  `MULTISHELL_LINUX_MEMORY` and `MULTISHELL_LINUX_CPUS` change that. Agents
  working in parallel check macOS only, and the lead runs Linux on their
  combined work.
- **Keep TODO.md current**, updated in the commit that lands the work. Each step
  is a `<details>` block; a blank line after `<summary>` lets the Markdown
  inside render. It stays `<details open>` until every item in it is done.
- **Leftovers are fixed, not filed.** A step's report lists what it left; the
  lead sends back anything that is a defect or a Swift difference with no
  reason, and records only what waits for a later step or the owner.

## Decisions so far

Docs/develop/rust-port.md has each with its reason; these are the ones that
shape the work:

- **GPUI 0.3.0 from crates.io**, with `font-kit` on macOS (else no text draws)
  and `x11` and `wayland` on Linux (else no window opens).
- **Crates**: the GPUI app, a daemon library with no GPUI, the `multishell`
  binary (helper and `multishell daemon`), `multishell-core` (the state file's
  model and store, which the daemon and the app both read),
  `multishell-highlight`, `multishell-packaging` and `multishell-test-support`.
- **No panics outside tests, and `unsafe` only where nothing safe will do.**
  Lint denies `unsafe_code`, `unwrap_used`, `expect_used`, `panic` and
  `unreachable`; root `clippy.toml` allows the last four in tests. Reach for
  std, tokio, rustix or a maintained crate (pty-process, process-wrap, sysinfo)
  first. The owner allowed the exception on 2026-12-16;
  Docs/develop/rust-port.md has its rules.
- **A daemon per host.** Ptys, sessions, git, files, agents, hooks and services
  run in it; the app runs one in-process for this machine over the same wire
  format, and reaches others with `ssh -T <host> multishell daemon --stdio`.
- **libghostty-vt for the terminal**, on both sides of the daemon: the daemon's
  copy is the truth, the app's draws.
- **Our own controls in `crates/multishell/src/components/`**, generic in name
  and behaviour so any feature can reuse them (`text_field`, not `name_field`).
  Not gpui-kit's `gpui-base`: it needs `gpui-pre`, whose types do not mix with
  crates.io `gpui`. Revisit if it moves to the `gpui` crate.
- **Blitz for rendered tabs** on both platforms, as step 12h.
- **Swift's sizes and look**: metrics from UIMetrics in `metrics.rs`, the Swift
  theme files embedded unchanged, Fluent for words.
- **Screenshots in every build**: `multishell-cli debug screenshot <path>`
  shoots a running app's window. `MULTISHELL_SCREENSHOT=/x.png` with
  `MULTISHELL_WINDOW_SIZE=1280x800` shoots the first frame, and
  `MULTISHELL_UNATTENDED=1` keeps a window from taking focus.

## Running it

- `make run` starts the app from the working tree; `make test` and `make lint`
  check it.
- `Scripts/linux-run.sh make test` runs the same on Linux, in Apple's
  `container` (`container system start` first), with line-table debug info and
  two jobs.
- `Scripts/screenshots/rust.sh <out-dir>` shoots the Rust app;
  `Scripts/linux-run.sh Scripts/screenshots/rust.sh <out-dir>` does it on Linux
  under Xvfb.

## Where things are

- `crates/multishell`: the GPUI app, one module per feature.
- `crates/multishell-daemon`: sessions, git, files, agents and services, with no
  GPUI. `crates/multishell-cli`: the `multishell` binary.
  `crates/multishell-core`: the state file's model and store.
  `crates/multishell-highlight`: syntax colours. `crates/multishell-packaging`:
  the `.app`, the Linux layout and the remote helpers.
- Parked in the ignored `.build/wip/` and `.build/reference/`: early code kept
  to copy from, never built, and deleted in the cleanup pass.
- Docs/develop/rust-data-flow.md draws how data moves between the app, the
  daemons, the helper and agents, as D2 sources with rendered SVGs.
- The Swift app is on `main`, readable in the detached checkout at
  `.worktrees/swift-reference` or with `git show main:<path>`. Never edit it.
- The Swift baseline is in `.build/screenshots/swift/` with INDEX.md and
  MISSING.md; `Scripts/screenshots/fixture.sh` and `capture.sh` rebuild it. Rust
  shots go to `.build/screenshots/rust/`.

## Rules that came from incidents

- A test or probe shell runs with `HISTFILE=` empty and a scratch `HOME`.
- Nothing may write to `~/.claude`, an agent's config, rc or history files, or
  the installed app's state. The Swift debug build shares the installed app's
  bundle id, so its launches wrote the account's preferences: never launch it
  again until it has its own.
- Never drive the desktop: no synthetic clicks or keys, no Apple events, no
  screen capture. Look at the app only through its own screenshot.
- Never `git stash`; park work in a throwaway commit instead.
- One shell command per tool call; no `&&` chains.
- Never remove a worktree with the Trash setting on under macOS: the daemon uses
  the account's real Trash whatever `HOME` says, and test runs left folders
  there.
- Commit signing goes through 1Password and fails while the screen is locked.
  Leave the slice staged, note its tree with `git write-tree`, and commit when
  it works. Never turn signing off.
- Never wait with a `pgrep -f` loop: it matches its own command line and never
  ends. Wait on the background task's own notice.
- AGENTS.md has the code rules.
