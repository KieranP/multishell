# Picking up the Rust rewrite

Read this first when resuming the port. It says what done means, how the work is
run, and where everything is.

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

## What binds and what does not

The app is written fresh, as an idiomatic Rust GUI application. The Swift app is
a reference for what the program does, never for how it was built. Its
structure, its one AppModel, its file and type layout, and the engineering
choices in Docs/design are all open. What binds is what a user sees and does,
Swift state files loading, and the socket protocol. Docs/develop/rust-port.md
has the decisions taken so far, and Docs/develop/rust-app-architecture.md says
where state lives.

## How the work runs

- **In slices, each one working before the next.** The order is in TODO.md:
  boot, tabs, terminals, projects, worktrees, and so on. A slice is done when it
  runs on macOS and Linux, lint and tests pass, and its views have been compared
  with the Swift baseline once the helper can take screenshots.
- **Commit each slice before starting the next**, on this branch, with a subject
  tag (`[Feature]`, `[Bugfix]`, `[Refinement]`, `[Performance]` or `[Docs]`).
  Stage only the slice's own files: other agents may have work in progress in
  the tree.
- **Keep TODO.md and PROGRESS.md current.** TODO.md holds what remains, in
  order. PROGRESS.md is a dated log of what landed and how it was checked.
- **Parallel agents** suit building blocks that do not depend on each other.
  Give each its own crate or module, its own `CARGO_TARGET_DIR`
  (`target/agent-<name>`) and `MULTISHELL_TARGET_SUFFIX`. Agents never
  `git add`, commit or stash; the lead stages and commits.

## Where things are

- `crates/multishell`: the GPUI app, one module per feature.
- `crates/multishell-daemon` (from step 3): what runs on the machine a worktree
  lives on, in-process locally and over ssh remotely; see
  Docs/develop/rust-daemon.md. Remote hosts are new to the port, beyond what
  the Swift app did.
- `crates/multishell-cli` (from step 4): the `multishell` helper and
  `multishell daemon`.
- `crates/multishell-highlight`: tree-sitter highlighting.
- `crates/multishell-process` and `crates/multishell-core`: building blocks from
  the first agents. Pull their pieces into the app as each slice needs them,
  then delete the crates.
- The Swift app is on `main`. Read it from a detached checkout:
  `git worktree add --detach ../swift-reference main` from the main checkout, or
  `git show main:<path>`.
- The Swift baseline screenshots are in `.build/screenshots/swift/`.
  `Scripts/screenshots/` rebuilds them and takes the Rust ones.
- `Scripts/linux-run.sh <command>` runs anything in the Linux container, on the
  podman VM (`podman machine start` first).

## Rules that came from incidents

- A test or probe shell runs with `HISTFILE=` empty and a scratch `HOME`.
- Nothing may write to `~/.claude`, an agent's config, rc or history files, or
  the installed app's state.
- Never drive the desktop: no synthetic clicks or keys, no Apple events. Look at
  the app only through its helper's `debug screenshot`.
- Never `git stash`; park work in a throwaway commit instead.
- One shell command per tool call; no `&&` chains.
- AGENTS.md has the code rules.
