# Rust port: what remains

The goal and what binds it are in Docs/develop/rust-port.md. The app is rebuilt
in steps. Each step runs on macOS and Linux, passes lint and tests, and is
compared with the Swift baseline before the next begins. Each commit gets a
PROGRESS.md section of what it added, changed and fixed.

## Needs the owner

- The dark baseline: switch System Settings to Dark for one capture run, once
  the Swift debug build has its own bundle id.
- Tried by the owner on 2026-12-11: the tabs step works. Still to look at on
  screen: the traffic lights' place in the header band.
- Step 5 on screen: New Project's folder picker and its alert, the project
  menu's Remove Project and its prompt, dragging a project, the chevron.

## Building blocks

These land in the app only as a step uses them, and are deleted when empty.

- **Core** joined the workspace at step 5 with what that step uses: the model,
  the store and the Swift-exact JSON encoder. Files outside its build wait for
  their step in `.build/wip/multishell-core-pending`, under their crate paths:
  `model/review*`, `choices`' display names, `.multishell.json` and trust. Its
  themes and words were dropped; the app has its own. Step 10 took `agents*`,
  `shared/agents*`, `shared/hooks*` and `integrations*`, and deleted
  `sessions*`, which nothing needed.
- **Process** (`.build/reference/multishell-process`, outside the workspace).
  Stopped part way; one test is flaky on Linux. The step that takes a piece
  checks and fixes it. Its `socket` module (copied to the daemon at step 4) and
  its executable lookup (copied to the daemon's `executable.rs` at step 5) are
  dead here and can go.
- **Highlighting** (`.build/wip/multishell-highlight`, 245 tests on both
  platforms). Step 12 moves it back to `crates/` and the workspace.
- **Terminal** material is with step 3: `crates/multishell/src/terminal/`
  (config, keybinds, colours, key map) and `.build/wip/terminal-engine/`.
- **Swift baseline** (`.build/screenshots/swift/`): 309 light shots, 12 themes
  by 24 views, settings pages once. Missing: the dark set, the pull-request page
  after its checks load (capture.sh now waits 8 s), and dialogs, sheets, menus
  and tooltips, which the helper cannot shoot. The helper calls capture.sh makes
  are what the Rust helper must answer.

## Open issues to settle as their step lands

- Swift debug builds share `io.multishell.app` with the installed app; give them
  their own bundle id before any capture rerun. The Rust app must never share
  the installed app's identity or state either.
- `portable_name` counts chars where Swift counted graphemes, so a worktree name
  with combining marks gets a different debug file name.
- Linux has no answer yet for where an editor app is found.
- Five permission tests do nothing in the container, which runs as root.
- The OpenCode plugin's ~100 node tests need `nodejs` in the container.
- Ten grammars build from pinned archives, so a cold build needs the network.
- Docs/design/files/syntax-highlighting.md still names the `(?>` group and
  UTF-16 offsets; Swift's DiffHighlightingTests port with the diff model.
- Linux draws in DejaVu Sans; install the font the shots settle on (Inter or
  another) in the container.

## Left over from finished steps

Waiting for a later step:

- Menus and dialogs (17): the Split and Fetch items, quit and close dialogs for
  a working agent, the unsafe-paste confirmation.
- Settings (16): Auto Rename's agent, model and effort, notifications, keys.
- File tabs (12): the Files panel's file open, All changes button and row menu
  items that open a file; the find text a search passes to its tab.
- Review, PR and CI pages (13, 14): a saved panel mode naming one shows Files.
- File tabs (12): file and All changes tabs are kept and saved but not drawn;
  embedded repositories become change targets with their readers.
- The repository's `.multishell.json` file lists and their checks wait with
  `.multishell.json` in `.build/wip/multishell-core-pending`.
- The project sort override and the icon picker (16): 25 of Swift's icon names
  draw a bundled glyph, the rest the folder, as SF Symbols cannot be bundled.
- A Linux dock shows the badge only once packaging (19) installs
  `multishell.desktop`.
- The helper's commands not in this build exit 2 and join with their step.
- Builds for other systems sit beside the app until packaging (19).

Left, with a reason:

- A worktree at a folder whose path is not UTF-8 is left out of the sidebar, as
  hook and session environments and branch names are text.
- The host socket path must fit `sun_path`, so a home over about 55 bytes cannot
  serve; two apps of one build on one host share its daemon.
- Keys typed while a host is away go nowhere, as remote-hosts.md binds.
- GPUI cannot tell a minimized window; GNOME takes Ctrl+Alt+arrows.
- Auto Rename's nothing-to-name check lacks branch tips in the app, so "at the
  base's tip" is refused by the daemon, not before the run.
- Right-click word select is not built.
- Search answers once git ends, with the old rows kept until then, as the
  protocol has no reply that answers more than once; files sort in git's byte
  order; Linux greps in `C.UTF-8`; the page searches again when git counts move,
  not on every watched path.
- On macOS a refused connect reads as no daemon, so a wedged old build's daemon
  does not keep its folder from removal after 30 unused days.
- Linux sheets follow the desktop's light or dark only where GPUI can read it;
  otherwise they draw light.
- A copied directory is walked and copied file by file, not cloned whole.
- A remote build copied before the `last-used` marker counts its copy time as
  its last use.
- Unproven: a late kill after a failed wait could reach a reused process group;
  ending an add forgets hosts without the 2 s grace; a worktree appearing at a
  symlinked alias during its pre-create hook while a removal starts on it; the
  read side of a drop during attach has no test; the worktree row's dot is a
  fixed 7 px where Swift scaled it.

Only the owner can check, on screen: live typing, key repeat, IME candidates,
cursor blink, trackpad speed, VoiceOver and Orca labels, the waiting pulse,
drags, sheets, menus and dialogs, the New Worktree sheet's agent toggle, the
sort menu, the filter field, the Hidden section, the hand-drawn project glyphs,
and the project name's weight against SF Pro Medium.

## Steps

Each step adds the helper requests its views need, so its comparison can set up
the fixture's state and shoot through `multishell` as Scripts/screenshots/
capture.sh does.

1. [x] **Boot.** A GPUI window titled Multishell, Quit on Cmd+Q or Ctrl+Q.
2. [x] **Tabs.** Chrome at Swift sizes, a strip with new, close, select, rename
       and drag reorder, overflow arrows, the no-tab placeholder, and the app
       saving a PNG of its own window.
3. [x] **Terminals through the daemon.** See PROGRESS.md. 3b. [x] **Shell
       integration and state.** The zsh, bash and fish integration, OSC 7
       directory, OSC 133 marks, titles from the shell, and the tab's state dot.
4. [x] **Helper and socket.** The `multishell-cli` crate, the daemon serving the
       helper's socket with the same protocol, and the requests only a window
       answers forwarded to the app: `info`, `quit`, `window size`,
       `debug screenshot`, `tabs open` and `tabs select`, `config global set`.
5. [x] **Projects.** The state directory, the Swift state file loaded and saved
       unchanged, settings typed; add, remove and reorder projects in the
       sidebar; missing projects dimmed; `projects add` and `list`.
6. [x] **Worktrees.** Listed per project from git, selected, created and
       removed, hooks, ports; each worktree with its own tabs.
7. [x] **Git state.** Status, line-count badges, ahead arrows, merged branches,
       the watcher and paced reads.
8. [x] **Remote hosts.** `multishell daemon` over `ssh -T`, a long-lived daemon
       per host that sessions outlive, reattach on reconnect, install of the
       matching build, a host per project. New to the port, so it gets its
       design file under Docs/design. Checked against the Linux container
       running sshd. Every later step is checked on a local and a remote
       project.
9. [x] **Groups and splits.** Pane trees, drag and drop, drop bands.
10. [x] **Agents.** Detection, launch, hooks, reports, workers, program status,
        notifications, Agents Dashboard, auto rename.
11. [x] **Files panel.** Files, Changes and Search pages.
12. [ ] **File tabs.** Highlighted text, diffs, unified and split, find, image
        tabs, All changes tab, rendered tabs (Blitz).
13. [ ] **Review.** Comments, Review page, Send handoff.
14. [ ] **Services.** Pull request and CI pages, merge path, base updates.
15. [ ] **Quick switcher.**
16. [ ] **Settings window.** Every page, shortcuts, actions, export, trust.
17. [ ] **Dialogs, alerts and menus.**
18. [ ] **Debug Info.**
19. [ ] **Packaging.** macOS .app and Linux binary from the Makefile, and
        `multishell` builds for each OS and architecture a remote host may run,
        which the app installs over ssh.
20. [ ] **Final comparison.** Every view in every theme, light and dark, macOS
        and Linux, against the Swift baseline; each difference fixed or
        recorded.
21. [ ] **Docs.** README.md, REVIEW.md, COMPAT.md and THIRD-PARTY-NOTICES.md
        rewritten for the Rust app (they still name ThirdParty/, the Ghostty
        patches and Swift packages; the notices must list the crates and
        grammars the Rust build ships). Docs/design and Docs/develop describe
        the Rust app; no Swift left anywhere.
