# Rust port: what remains

The goal and what binds it are in Docs/develop/rust-port.md. The app is rebuilt
in steps. Each step runs on macOS and Linux, passes lint and tests, and is
compared with the Swift baseline before the next begins. Done steps move to
PROGRESS.md with how they were checked.

## Building blocks being written now

These land in the app only as a step uses them.

- [ ] Process: spawning, stopping, sockets, kernel reads
      (`crates/multishell-process`)
- [ ] Core: persisted state, themes, model values, words
      (`crates/multishell-core`)
- [ ] Highlighting (`crates/multishell-highlight`)
- [ ] Terminal: libghostty-vt, pty, GPUI element, input
      (`crates/multishell/src/terminal`)
- [ ] Swift baseline screenshots and the fixture and capture scripts
- [ ] Blitz spike for rendered tabs

## Steps

1. [x] **Boot.** A GPUI window titled Multishell, Quit on Cmd+Q or Ctrl+Q.
2. [ ] **Tabs.** The window's chrome at the Swift sizes in the default theme,
   then a tab strip with new, close, select, rename and reorder, and the no-tab
   placeholder.
3. [ ] **Terminals.** A tab runs the user's shell in a libghostty-vt pane, with
       shell integration, titles and state dots.
4. [ ] **Projects.** The state directory, the Swift state file loaded and
       saved unchanged; add, remove and reorder projects in the sidebar;
       missing projects dimmed.
5. [ ] **Worktrees.** Listed per project from git, selected, created and
       removed, hooks, ports; each worktree with its own tabs.
6. [ ] **Git state.** Status, line-count badges, ahead arrows, merged branches,
       the watcher and paced reads.
7. [ ] **Helper and socket.** `multishell` with every request and report, the
       same protocol; `debug screenshot`, which every later step uses for its
       comparison.
8. [ ] **Groups and splits.** Pane trees, drag and drop, drop bands.
9. [ ] **Agents.** Detection, launch, hooks, reports, workers, program status,
       notifications, Agents Dashboard, auto rename.
10. [ ] **Files panel.** Files, Changes and Search pages.
11. [ ] **File tabs.** Highlighted text, diffs, unified and split, find, image
        tabs, All changes tab, rendered tabs.
12. [ ] **Review.** Comments, Review page, Send handoff.
13. [ ] **Services.** Pull request and CI pages, merge path, base updates.
14. [ ] **Quick switcher.**
15. [ ] **Settings window.** Every page, shortcuts, actions, export, trust.
16. [ ] **Dialogs, alerts and menus.**
17. [ ] **Debug Info.**
18. [ ] **Packaging.** macOS .app and Linux binary from the Makefile.
19. [ ] **Final comparison.** Every view in every theme, light and dark, macOS
        and Linux, against the Swift baseline; each difference fixed or
        recorded.
20. [ ] **Docs.** Docs/design and Docs/develop describe the Rust app; no Swift
        left anywhere.
