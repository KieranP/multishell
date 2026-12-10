# Rust port: what remains

The goal and what binds it are in Docs/develop/rust-port.md. The app is rebuilt
in steps. Each step runs on macOS and Linux, passes lint and tests, and is
compared with the Swift baseline before the next begins. Done steps move to
PROGRESS.md with how they were checked.

## Needs the owner

- The dark baseline: switch System Settings to Dark for one capture run, once
  the Swift debug build has its own bundle id.
- Tried by the owner on 2026-12-11: the tabs step works. Still to look at on
  screen: the traffic lights' place in the header band.

## Building blocks

These land in the app only as a step uses them, and are deleted when empty.

- **Core** (`crates/multishell-core`, untracked, 431 tests). Ready: state
  file load and save with repair, themes, model values, words, the Swift-exact
  JSON encoder. Unwritten: typed settings in place of raw JSON, store
  mutations past `add_project`, `.multishell.json` and trust, hooks. Its shell
  scripts moved to the daemon in 3b; session reports and the control wire
  types were written in the daemon at step 4.
- **Process** (`crates/multishell-process`, untracked). Stopped part way; one
  test is flaky on Linux. The step that takes a piece checks and fixes it.
  Step 4 copied its `socket` module into the daemon's `helper_socket`; the
  copy here is now dead and can go.
- **Highlighting** (`crates/multishell-highlight`, untracked, 245 tests on
  both platforms). Joins at step 12.
- **Terminal** material is with step 3: `crates/multishell/src/terminal/`
  (config, keybinds, colours, key map) and `.build/wip/terminal-engine/`.
- **Swift baseline** (`.build/screenshots/swift/`): 309 light shots, 12 themes
  by 24 views, settings pages once. Missing: the dark set, the pull-request
  page after its checks load (capture.sh now waits 8 s), and dialogs, sheets,
  menus and tooltips, which the helper cannot shoot. The helper calls
  capture.sh makes are what the Rust helper must answer.

## Open issues to settle as their step lands

- Swift debug builds share `io.multishell.app` with the installed app; give
  them their own bundle id before any capture rerun. The Rust app must never
  share the installed app's identity or state either.
- Written files must keep Swift's 0644 mode; Core's tempfile writes give 0600,
  which matters for a `.multishell.json` in a repo (step 16, Export).
- `portable_name` counts chars where Swift counted graphemes, so a worktree
  name with combining marks gets a different debug file name.
- Linux has no answer yet for where an editor app is found.
- Five permission tests do nothing in the container, which runs as root.
- The OpenCode plugin's ~100 node tests need `nodejs` in the container.
- Ten grammars build from pinned archives, so a cold build needs the network.
- Docs/design/files/syntax-highlighting.md still names the `(?>` group and
  UTF-16 offsets; Swift's DiffHighlightingTests port with the diff model.
- Linux draws in DejaVu Sans; install the font the shots settle on (Inter or
  another) in the container.

## Left over from finished steps

- Tabs: the New Tab menu and the tab context menu; Close Pane apart from
  Close Tab; tooltips and accessibility labels; persisting the sidebar width
  and tabs; word-wise caret moves in the text field.
- Terminals: cursor blink; IME and dead keys (no input handler yet); mouse
  reporting to programs; autoscroll while dragging past the edge; the
  clear_screen, reset, font size and jump_to_prompt keybinds; re-reading the
  Ghostty config and theme after launch. Unchecked by hand: the wheel's
  direction (Zed's sign), live typing, copy and paste.
- Helper, unproven from step 4's review: zsh's `zsocket` connects blocking,
  so on Linux a zsh report may hang on a wedged app as the helper did (fixed
  there); a window reply over 16 MiB (a huge `debug screenshot`) is one frame
  and would end the app's daemon connection; the helper path sits in double
  quotes in the init scripts, so `$`, a backtick, `"` or `\` in a checkout
  path breaks reporting; `agent-hook` and `claude-hook` exit 2, which Claude
  Code reads as a blocking error, until step 10 ports them.
- Shell state, unproven from step 3b's review: posix_spawn after fork is
  not promised async-signal-safe on macOS; a negative OSC 133;D code reads as
  Failed where Swift read it as no code.
- Daemon, unproven suspicions from step 3's review: a session dropped mid
  drain SIGHUPs an already reaped pid; a failing kqueue or pidfd wait records
  exit -1 and leaves the child running; EINTR on a pty read reads as closed;
  a failed `AsyncFd::register` after spawn leaks the child; the pane's start
  task holds its attachment while closing, which could deadlock the client on
  a full channel. Two session tests do not prove their names: the hang-up one
  passes on the 3 s SIGKILL too, and the early-exit one leans on a 500 ms
  sleep.
- Shell integration (3b): OSC 7501 program status, the agents placeholder,
  and the agent's word, pid and duration in a report for step 10;
  worktree-relative tab titles (ShownPaneTitle's other half) for step 6.
  The dot has no tooltip or accessibility label yet, and its orbit ignores
  Reduce Motion. A long-lived remote daemon's integration folder sits in
  `/tmp`, which a cleaner may empty under it (step 8).
- Helper (4): every command but help, `info`, `quit`, `window size`,
  `debug screenshot`, `tabs open` and `select`, `config global set themeID`,
  the reports and `relay` exits 2 as not in this build; each joins with its
  step (`open`, `help environment`, projects, worktrees, panes, review, agent
  hooks). Refusal hints name some of those commands, as Swift's did.
  `tabs open` knows only the home folder as a worktree until step 5, and
  starts no agent until step 10; `--pid` has no ancestry walk; a theme set
  through the helper is not saved. GPUI cannot tell a minimized window, so
  `info` never says one is and `window size` never refuses one. The Waiting
  ring does not pulse yet. Cargo names the helper `multishell-cli` (see
  Docs/develop/rust-helper.md); packaging installs it as `multishell`.

## Steps

Each step adds the helper requests its views need, so its comparison can set
up the fixture's state and shoot through `multishell` as Scripts/screenshots/
capture.sh does.

1. [x] **Boot.** A GPUI window titled Multishell, Quit on Cmd+Q or Ctrl+Q.
2. [x] **Tabs.** Chrome at Swift sizes, a strip with new, close, select,
       rename and drag reorder, overflow arrows, the no-tab placeholder, and
       the app saving a PNG of its own window.
3. [x] **Terminals through the daemon.** See PROGRESS.md.
3b. [x] **Shell integration and state.** The zsh, bash and fish integration,
       OSC 7 directory, OSC 133 marks, titles from the shell, and the tab's
       state dot.
4. [x] **Helper and socket.** The `multishell-cli` crate, the daemon serving
       the helper's socket with the same protocol, and the requests only a
       window answers forwarded to the app: `info`, `quit`, `window size`,
       `debug screenshot`, `tabs open` and `tabs select`, `config global set`.
5. [ ] **Projects.** The state directory, the Swift state file loaded and
       saved unchanged, settings typed; add, remove and reorder projects in
       the sidebar; missing projects dimmed; `projects add` and `list`.
6. [ ] **Worktrees.** Listed per project from git, selected, created and
       removed, hooks, ports; each worktree with its own tabs.
7. [ ] **Git state.** Status, line-count badges, ahead arrows, merged branches,
       the watcher and paced reads.
8. [ ] **Remote hosts.** `multishell daemon` over `ssh -T`, a long-lived
       daemon per host that sessions outlive, reattach on reconnect, install
       of the matching build, a host per project. New to the port, so it
       gets its design file under Docs/design. Checked against the Linux
       container running sshd. Every later step is checked on a local and a
       remote project.
9. [ ] **Groups and splits.** Pane trees, drag and drop, drop bands.
10. [ ] **Agents.** Detection, launch, hooks, reports, workers, program status,
       notifications, Agents Dashboard, auto rename.
11. [ ] **Files panel.** Files, Changes and Search pages.
12. [ ] **File tabs.** Highlighted text, diffs, unified and split, find, image
        tabs, All changes tab, rendered tabs (Blitz).
13. [ ] **Review.** Comments, Review page, Send handoff.
14. [ ] **Services.** Pull request and CI pages, merge path, base updates.
15. [ ] **Quick switcher.**
16. [ ] **Settings window.** Every page, shortcuts, actions, export, trust.
17. [ ] **Dialogs, alerts and menus.**
18. [ ] **Debug Info.**
19. [ ] **Packaging.** macOS .app and Linux binary from the Makefile, and
        `multishell` builds for each OS and architecture a remote host may
        run, which the app installs over ssh.
20. [ ] **Final comparison.** Every view in every theme, light and dark, macOS
        and Linux, against the Swift baseline; each difference fixed or
        recorded.
21. [ ] **Docs.** README.md, REVIEW.md, COMPAT.md and THIRD-PARTY-NOTICES.md
        rewritten for the Rust app (they still name ThirdParty/, the Ghostty
        patches and Swift packages; the notices must list the crates and
        grammars the Rust build ships). Docs/design and Docs/develop describe
        the Rust app; no Swift
        left anywhere.
