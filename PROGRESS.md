# Rust port: progress

Newest at the bottom. Each entry says what landed and how it was checked.

## 2026-12-10

- 987cfba2 removed the Swift app. Cargo workspace at the root; Swift sources, tests, manifests, lint configs,
  Swift-only scripts and the Swift CI workflow deleted. The Swift app stays
  readable in the detached checkout of main at `.worktrees/swift-reference`.
- Makefile for the Rust build: `build`, `test` (in the write sandbox, with no
  login shell), `lint`, `format`, the same on macOS and Linux.
- `Scripts/linux-run.sh` and `Scripts/linux/Containerfile`: a Debian container
  on the podman VM with zsh, bash, fish, tcsh, ksh, dash, git and GPUI's Linux
  libraries, and Xvfb to run the app; the image is tagged by the Containerfile's hash.
- Decisions recorded in Docs/develop/rust-port.md: GPUI, tokio, Fluent words,
  Linux equivalents, libghostty-vt for the terminal. The crate split was
  redrawn on 2026-12-11 around the daemon. Where state lives is in
  Docs/develop/rust-app-architecture.md.
- b81840b5, step 1 (boot): `crates/multishell` opens a GPUI window titled
  Multishell, with Quit on Cmd+Q (Ctrl+Q on Linux) and in the app menu.
  Checked by running the binary for a few seconds on macOS, and under Xvfb with
  software Vulkan in the Linux container; both stayed up until stopped. Clippy
  clean. AGENTS.md rewritten for Rust; PORT.md says how to resume the port.

## 2026-12-11

- 4b67ce19, step 2 (tabs): the sidebar, header band, tab strip and placeholder
  at Swift sizes in the default dark theme. Tabs open, close, select (click,
  Ctrl+Tab, Cmd+1 to 9), rename in place and reorder by dragging, and the strip
  fits and scrolls by Swift's TabStripLayout rules. The app saves a PNG of its
  own window (`MULTISHELL_SCREENSHOT`, `Scripts/screenshots/rust.sh`) without
  taking focus: Metal offscreen on macOS, X11 GetImage under Xvfb. Checked: 171
  tests on macOS and 174 on Linux, clippy clean on both, both apps stayed up
  until stopped, and 2560x1600 shots match the Swift baseline's sidebar,
  header, strip and tab sizes. Linux draws in DejaVu Sans, the only font in
  the container. Hover, rename and drag are unchecked on screen.
- Building blocks finished or stopped, all untracked until a step takes them:
  Core (431 tests on macOS, 430 on Linux), highlighting (245 on both), the
  terminal's config and key map (55 on macOS), the process crate (stopped part
  way). Blitz picked for rendered tabs from a spike. The Swift baseline holds
  309 light shots; its capture launches wrote the account's preferences file,
  so it stays stopped until the Swift debug build has its own bundle id. The
  owner checked the file afterwards and found it fine.
- 7967b31c planned the daemon (Docs/develop/rust-daemon.md): a daemon per
  host, in-process here and over ssh elsewhere, with agent status and file
  events flowing to the app through it. Recorded the decisions so far,
  including our own components over gpui-kit's `gpui-base`.
- becac7f8 made the text field a generic component (`components/text_field`):
  the owner chooses focus and commit-on-leave, every edit is reported. `make
  run` added. Checked: 171 tests and clippy clean on macOS.
- The owner tried the app on screen: tabs, rename and Cmd shortcuts work. A tab
  drag within a strip slides live with no insertion line, as Swift's did; kept
  as is, the line comes with cross-group drags in step 9.
- Step 3 (terminals through the daemon) started.
- Removed ThirdParty/ (the Ghostty submodule, the Ghostty and tree-sitter
  patches), Scripts/build-ghostty.sh, Scripts/fetch-grammars.sh and
  .prettierignore. libghostty-vt comes as a git dependency, patch 0002's fix
  is host-side, and the highlight crate pins its own grammars.
- Step 3, terminals through the daemon: `crates/multishell-daemon` runs each
  tab's login shell in a pty with a libghostty-vt per session, over the
  framed protocol on an in-process duplex; each pane attaches with a VT
  snapshot, then draws, types, resizes, scrolls back, selects and copies.
  JetBrains Mono is embedded. A review fixed five bugs test first: Cmd
  character keybinds never fired, a request after a hang-up waited forever,
  a paste over 16 MiB dropped every session, dropping the client left its
  shells running, and wide or combining text got the wrong underline width.
  Window shortcuts add Shift on Linux so Ctrl+W and Ctrl+T reach readline.
  The terminal shot matches Swift's within 0.2% on macOS and Linux; glyphs
  are a shade thinner on macOS (GPUI's rasteriser).
- Step 3b, shell integration and state. The daemon writes the zsh, bash and
  fish startup files into a private temporary folder, then starts zsh through
  `ZDOTDIR`, bash with `--init-file`, and fish with `-C`. Its libghostty reads
  the shell's OSC 133 marks, OSC 7 directory, titles and bell, and keeps each
  session's title, directory and state (Working, Done or Failed). Each client
  says whether it shows the session in a pane being looked at, which clears
  Done, and a click on the dot clears any state. The tab shows the user's name,
  else the shell's title without an agent's status glyph, else the directory.
  The tab glyph carries Swift's corner badge: an orbiting arc, a dot or a
  square, sized by the theme's `state_dot_scale`. bash now writes its own
  `133;D` and runs its hooks for the marks with no helper.
- Fixed test first while there: on macOS a session's program had no
  controlling terminal: fish refused to start and zsh ran without one. The
  earlier test passed only because sh takes the terminal itself.
  Core's three key-order tests now sort what they read; the encoder already
  sorted, so no state file differed.
- Checked: real zsh, bash and fish 4 through the daemon on macOS (Done,
  Failed, Working, seen, clear, title and `cd`), and zsh and bash on Linux,
  whose fish 3.6 writes no marks. The Swift script tests are ported as 88
  tests in `shell_integration/script_tests/`; skipped ones were already in
  `scripts.rs`, wait for the socket (SessionReports, step 4) or name what Rust
  has no counterpart for. `make test`: 1205 tests on macOS, 1204 on Linux;
  `make lint` clean on both.
  `Scripts/screenshots/rust.sh` adds `shell-state.png`: a real zsh types
  `false`, and the tab shows its title and a Failed square on macOS and Linux.
  Not checked on screen: the orbit's motion, the click that clears, and a dot
  clearing as the pane takes focus.
- Step 3b's review fixed, test first: a directory report naming another
  machine (fish over ssh) was taken as a local path; one shell-state test
  read a stale copy and could not fail. It found no fd leak, quoting gap or
  state rule apart from Swift's.
