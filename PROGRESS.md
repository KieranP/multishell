# Rust port: progress

Newest at the bottom. Each entry says what landed and how it was checked.

## 2026-12-10

- Cargo workspace at the root; Swift sources, tests, manifests, lint configs,
  Swift-only scripts and the Swift CI workflow deleted. The Swift app stays
  readable in the detached checkout of main at `.worktrees/swift-reference`.
- Makefile for the Rust build: `build`, `test` (in the write sandbox, with no
  login shell), `lint`, `format`, the same on macOS and Linux.
- `Scripts/linux-run.sh` and `Scripts/linux/Containerfile`: a Debian container
  on the podman VM with zsh, bash, fish, tcsh, ksh, dash, git and GPUI's Linux
  libraries, and Xvfb to run the app; the image is tagged by the Containerfile's hash.
- Decisions recorded in Docs/develop/rust-port.md: GPUI, tokio, three crates
  (app, helper with the shared protocol, highlighting), Fluent words, Linux
  equivalents, libghostty-vt for the terminal. Where state lives is in
  Docs/develop/rust-app-architecture.md.
- Commit 2, step 1 (boot): `crates/multishell` opens a GPUI window titled
  Multishell, with Quit on Cmd+Q (Ctrl+Q on Linux) and in the app menu.
  Checked by running the binary for a few seconds on macOS, and under Xvfb with
  software Vulkan in the Linux container; both stayed up until stopped. Clippy
  clean. AGENTS.md rewritten for Rust; PORT.md says how to resume the port.
