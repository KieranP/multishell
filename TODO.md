# Rust port: what remains

The goal and what binds it are in Docs/develop/rust-port.md. The app is rebuilt
in steps. Each step runs on macOS and Linux, passes lint and tests, and is
compared with the Swift baseline before the next begins. Done steps move to
PROGRESS.md with how they were checked.

## Building blocks being written now

These land in the app only as a step uses them.

- [ ] Process: spawning, stopping, sockets, kernel reads
      (`crates/multishell-process`). Stopped part way, with one test flaky on
      Linux. A step that needs a piece takes it from there, checks it and
      fixes it.
- [x] Core: state file load and save, themes, model values, words
      (`crates/multishell-core`, 431 tests). Pulled in per step. Still to do
      there: typed settings in place of raw JSON, store mutations past
      `add_project`, `.multishell.json`, hooks, shell launch, session reports,
      the control wire types. Written files must keep Swift's 0644 mode, not
      tempfile's 0600. The decisions in its report go into rust-port.md when
      it folds in.
- [x] Highlighting (`crates/multishell-highlight`), 245 tests on both
      platforms; joins the app at step 11
- [ ] Terminal: Ghostty config, keybinds, colours and key mapping are in
      `crates/multishell/src/terminal` (55 tests, macOS only so far). The
      unfinished engine wrapper, frame builder, find and selection are in
      `.build/wip/terminal-engine/`. Still to write: pty (reader, writer and
      waiter threads, `setsid` and `TIOCSCTTY`), the GPUI entity, view and
      element, image cache, links. libghostty-vt needs `rust-version` 1.96.
- [x] Swift baseline: 309 light-appearance shots in `.build/screenshots/swift/`
      (12 themes x 24 views, settings pages once), INDEX.md and MISSING.md
      beside them. Still to take: the dark set (needs the owner to switch
      System Settings to Dark), and the pull-request shots again (each caught
      "Reading the checks"; capture.sh now waits 8 s). Dialogs, sheets, menus
      and tooltips cannot be shot through the helper. Never rerun it until
      the debug build has its own bundle id, as its launches wrote to the
      account's `io.multishell.app.plist`. The helper calls `capture.sh`
      makes are the list the Rust helper must answer in step 7.
- [x] Blitz spike for rendered tabs: Blitz chosen (rust-port.md)

## Left over from finished steps

- Tabs: the New Tab menu and the tab context menu; Close Pane apart from
  Close Tab; tooltips and accessibility labels; persisting the sidebar width
  and tabs; word-wise caret moves in the text field; checking the traffic
  lights' inset on screen (the screenshot leaves them out).
- Linux: install Inter (or the font the shots settle on) in the container, so
  shots compare closer to San Francisco than DejaVu does.

## Steps

Each step adds the helper requests its views need, so its comparison can set
up the fixture's state and shoot through `multishell` as Scripts/screenshots/
capture.sh does.

1. [x] **Boot.** A GPUI window titled Multishell, Quit on Cmd+Q or Ctrl+Q.
2. [x] **Tabs.** Chrome at Swift sizes, a strip with new, close, select,
       rename and drag reorder, overflow arrows, the no-tab placeholder, and
       the app saving a PNG of its own window.
3. [ ] **Terminals through the daemon.** `crates/multishell-daemon` with the
       protocol over an in-process duplex; the daemon runs the pty and a
       libghostty-vt per session; the app attaches with a snapshot, draws,
       types, resizes, scrolls back, selects and copies. A tab runs the
       user's login shell.
3b. [ ] **Shell integration and state.** The zsh, bash and fish integration,
       OSC 7 directory, OSC 133 marks, titles from the shell, and the tab's
       state dot.
4. [ ] **Helper and socket.** The `multishell-cli` crate, the daemon serving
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
21. [ ] **Docs.** Docs/design and Docs/develop describe the Rust app; no Swift
        left anywhere.
