# The Rust port

The goal is a native, idiomatic Rust Multishell with the same window and the
same features as the Swift app, running on macOS and Linux. It is written
fresh. The Swift app says what the program does, never how to build it.

What binds is what a user sees and does, Swift-written state files loading
unchanged, and the helper's socket protocol. The engineering choices recorded
in `Docs/design/`, Docs/develop and the Swift code are open, and a choice is
kept only where its reason still holds for users. Each design file is updated
as its feature lands, to say what the Rust app does and why.

The Swift code is gone from this branch. Read it in the checkout of `main` at
`.worktrees/swift-reference`, or with `git show main:<path>`.

## Crates

The program is organised by what it does, not by Swift's five libraries. There
are three crates, each for a concrete reason:

| Crate                         | Holds                                                                                                                                                                                                     |
| ----------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `crates/multishell`           | The app: a GPUI binary and a library of feature modules under `src/` (workspace, sidebar, terminal, tabs, files, git, services, agents, settings, theme, store, process, debug, words).                   |
| `crates/multishell-cli`       | The `multishell` helper binary, and a library of what the helper and the app both speak: the control protocol, session reports, agent hook payloads, the socket, state paths and the process-table reads. |
| `crates/multishell-highlight` | Tree-sitter highlighting and its grammars.                                                                                                                                                                |

- **The helper is its own crate** because hooks run it on every agent event.
  Linking GPUI would load the GUI frameworks into each of those runs. Zed's
  `cli` crate is split off for the same reason, and the app depends on it for
  the protocol.
- **Highlighting is its own crate** because it compiles 35 C grammars. Kept
  apart, an edit to the app never rebuilds them.
- **Everything else is a module of the app crate.** Modules are features, and a
  feature holds its state, its decisions and its views. Decisions are plain
  functions over plain data, tested without a window. Views read them and
  forward the user's answer, so Docs/develop/layout.md's rule that views decide
  nothing still holds. A module splits into a crate only when build time proves
  it should.

## Decisions

- **GPUI for the window** (gpui.rs, the crate Zed extracted). It draws its own
  chrome, which the hand-drawn window chrome in design/appearance already
  assumes, and runs on macOS and Linux.
- **tokio for async below the views.** GPUI's executor drives the views; the app
  bridges to a tokio runtime the way Zed's `gpui_tokio` does. Nothing blocks a
  runtime thread: blocking file work goes to `spawn_blocking`.
- **Our own `posix_spawn`**, not `std::process` or `tokio::process`: those fork
  when asked for `setsid`, and the Swift code chose posix_spawn with
  `POSIX_SPAWN_SETSID` to avoid forking the app. Children reset every signal to
  its default, since Rust's runtime ignores SIGPIPE and a child inherits that.
- **A child's exit is awaited, not waited on a thread**: kqueue `EVFILT_PROC` on
  macOS, a pidfd on Linux, each behind tokio's `AsyncFd`.
- **Fluent for user-visible words**, in the app's `words` module, looked up by
  key at the call site. The helper speaks English, as design/translation.md
  says. Counted forms are Fluent plurals. design/translation.md's rules hold
  otherwise.
- **Paths are `PathBuf`, durations `std::time::Duration`.** `url::Url` only for
  real URLs.
- **Errors are typed**, one `thiserror` type per failure a caller tells apart.
  `Display` is the log's form; what the user sees still comes from the
  catalogue.
- **Linux equivalents** of the Darwin reads: `/proc` for the process table,
  arguments, usage and descriptors; PSI (`/proc/pressure/memory`) for memory
  pressure; `MSG_NOSIGNAL` where macOS sets `SO_NOSIGPIPE`; XDG directories
  where macOS uses `~/Library`. A Linux reading that has no equal (the GPU
  ledger) answers `None` rather than a guess.
- **libghostty-vt for the terminal**, through the `libghostty-vt` crate
  (libghostty-rs) pinned to a git rev at vt-1.0.2, with our own GPUI renderer,
  input mapping and pty. libghostty's embedding API is macOS-only. vt 1.0 has
  OSC 7501, per-terminal memory, OSC 133 marks, Kitty keys, find and paste
  safety built in, so patches 0004 to 0007 go and Ghostty's VT behaviour
  stays. `alacritty_terminal`, as Zed uses it, would need a fork for 7501 and
  133. Cost: we own what Ghostty's app layer did, and every build needs Zig
  0.17.

## Open questions

- **The rendered page on Linux.** design/files/rendered-tabs.md picked WebKit so
  a README's raw HTML draws as on GitHub. GPUI can host a `WKWebView` on macOS
  (its `NativeView`), but has no child view on Linux. The options are an HTML
  renderer drawn into GPUI on both platforms (Blitz), WebKit on macOS with
  another renderer on Linux, or the native renderer the owner turned down. That
  needs the owner's pick.

## Conventions

- **Edition 2024, workspace lints.** `cargo fmt`, and
  `cargo clippy --all-targets -- -D warnings` clean, for every crate touched.
- **Visibility starts private.** `pub(crate)` for another module, `pub` only
  where another crate reads it; `unreachable_pub` finds the rest.
- **One concern a module**, named for its main type or job in snake_case.
  `foo.rs` beside a `foo/` folder, never `mod.rs`.
- **Tests sit in the file they test**, `#[cfg(test)] mod tests`, or in a crate's
  `tests/` folder when they run its public API end to end. Names are sentences:
  `a_line_split_across_appends_comes_out_whole`. Every Swift test's behaviour is
  ported; one for an Apple-only API gets a Linux twin or a
  `#[cfg(target_os = "macos")]`.
- **OS branches** (`#[cfg(target_os = ...)]`) only in the `process` and
  `platform` modules and the cli crate's system reads. A type with two
  implementations keeps one API and puts each in `macos.rs` and `linux.rs` under
  its module.
- **Comments say why, two lines at most**, as CLAUDE.md says.
- **No dead code, no stubs left behind, no copied helpers.**

## Safety while testing

- A test's shell runs with `HISTFILE=` and a scratch `HOME`, never the
  account's.
- No test writes to `~/.claude`, an agent's config, rc or history files, or the
  installed app's state.
- No test opens anything on the desktop or drives the GUI.

## Checking Linux

`cargo check --target aarch64-unknown-linux-gnu -p <crate>` type-checks the
Linux branches from the Mac. `Scripts/linux-run.sh cargo test -p <crate>` runs
them in a Debian container with zsh, bash, fish, tcsh, ksh, dash and git. Set
`MULTISHELL_TARGET_SUFFIX` to keep a second container's build apart.
