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
  `model/review*`, `choices`' display names, `.multishell.json` and trust. Its themes and words were dropped; the app has its own. Step 10 took
  `agents*`, `shared/agents*`, `shared/hooks*` and `integrations*`, and deleted
  `sessions*`, which nothing needed.
- **Process** (`.build/reference/multishell-process`, outside the workspace). Stopped part way; one
  test is flaky on Linux. The step that takes a piece checks and fixes it. Its
  `socket` module (copied to the daemon at step 4) and its executable lookup
  (copied to the daemon's `executable.rs` at step 5) are dead here and can go.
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

- Tabs: the New Tab menu and the tab context menu; tooltips and accessibility
  labels; persisting the sidebar width; word-wise caret moves in the text
  field.
- Terminals: cursor blink; IME and dead keys (no input handler yet); mouse
  reporting to programs; autoscroll while dragging past the edge; the
  clear_screen, reset, font size and jump_to_prompt keybinds; re-reading the
  Ghostty config and theme after launch. Unchecked by hand: the wheel's
  direction (Zed's sign), live typing, copy and paste.
- The process crate's `socket*` and executable code are dead copies now
  that the daemon holds them; delete them when the process crate joins.
- Helper, unproven from step 4's review: zsh's `zsocket` connects blocking, so
  on Linux a zsh report may hang on a wedged app as the helper did (fixed
  there); a window reply over 16 MiB (a huge `debug screenshot`) is one frame
  and would end the app's daemon connection; the helper path sits in double
  quotes in the init scripts, so `$`, a backtick, `"` or `\` in a checkout path
  breaks reporting.
- Shell state, unproven from step 3b's review: a negative OSC 133;D code reads
  as Failed where Swift read it as no code.
- `tests/sessions.rs` fails about one run in 40 on macOS with "the session
  went quiet", a 10 s wait for output, each time in a different test; seen
  before and after the 2026-12-11 spawn rewrite. Cause unknown.
- Daemon, unproven suspicions from step 3's review: a session dropped mid drain
  SIGHUPs an already reaped pid; a failing wait on the child records exit -1
  and leaves the child running; the pane's start task holds its attachment
  while closing, which could deadlock the client on a full channel. Two session tests do not prove their names: the hang-up one passes on
  the 3 s SIGKILL too, and the early-exit one leans on a 500 ms sleep.
- Shell integration (3b): the dot has no tooltip or accessibility label yet,
  and its orbit ignores Reduce Motion.
- Helper (4): every command but help, `info`, `quit`, `window size`,
  `debug screenshot`, `tabs open`, `select`, `close`, `move` and `resize`,
  `panes split`, `select` and `close`, `config global set themeID`,
  `projects list` and `add`, `worktrees` (steps 6 and 9), the reports and
  `relay`, and step 10's `board list`, `ui`, `debug report` and
  `notifications` and agent hooks exits 2 as not in this build; each joins
  with its step (`open`, `help environment`, the other `projects`, `tabs` and
  `panes` subcommands, review). Refusal hints name some of those commands, as
  Swift's did. GPUI cannot tell a minimized window, so `info` never
  says one is and `window size` never refuses one. The Waiting ring does not
  pulse yet. Cargo names the helper `multishell-cli` (see
  Docs/develop/rust-helper.md); packaging installs it as `multishell`.
- Projects (5): the project icon's kind and tint, tooltips, the row's fetch and
  state slots, and the sort and filter menus are not drawn or do nothing yet.
  The removal prompt does not name live terminals, hooks or worktrees. Git runs from `PATH` with no login-shell `PATH` or `xcrun` shim lookup. Themes the user installed are not read; a saved id with no
  built-in draws Multishell Dark. The context menu is drawn by GPUI, not the
  system's. `projects add` that fails only refuses; Swift also showed the alert.
  The project name draws a shade lighter than SF Pro Medium on macOS.

- Worktrees (6): the New Worktree sheet has the branch field, its check, the
  planned folder and progress, but no Based-on picker, existing-branch toggle
  or agent choice; the sidebar has no Hidden section, sort menu, rename field
  or row tooltips. A failed stage shows the red square
  dot where Swift drew a warning triangle at the row's end. Not ported: the
  linked and copied file lists, the `.multishell.json` hooks and their trust
  (step 17), the guard against removing a worktree a submodule's work sits
  in, keeping a port block past its worktree's record, a helper that hangs up
  stopping its pre-create hook, and waiting on a removal already running.
  An already listed path is refused before the pre-create hook; Swift ran the
  hook, claimed nothing and let git refuse, but stages here key on the path.
  An unshown macOS window (`MULTISHELL_UNATTENDED`) settles the saved state
  on each change, as Linux's does, but lays out, and so starts a tab's shell
  and learns its widths, only when a screenshot draws it.
  Unchecked on screen, since no agent may drive the desktop: the sheet, the
  removal prompt and its Force Deletion notice, the row menus, Cancel and
  Dismiss clicks.

- Git state (7): no badge tooltip. Not read yet: unfinished merges and
  rebases and pull request evidence (step 14), the Files panel's file list
  (11), `.multishell.json` changes (17), an embedded repository as a change
  target of its own. The filter, Hidden section and board do not exist, so no
  row is wanted for them. Counts group with a comma in every locale. The
  merge read budget's wiring into the watch's rounds has no test of its own;
  the log's rules do. Unchecked on screen: window activation turning the
  watch's frontmost reads on and off (an unattended run counts as
  frontmost), and the removal dialog led by Remove with Branch. Unproven from
  step 7's review: a return to the front does not forget the ignore answers
  (only the round does, where the spec says both); the watch's `is_dir`,
  `canonicalize` and records reads run on its async task, not a blocking
  thread.

- Remote hosts (8): git's arguments, a hook's `cd` line, branch names and a
  session's environment are still text, so a worktree whose folder is not
  UTF-8 is read and listed but not made or removed. Builds for another system
  must sit beside the app as `multishell-<os>-<arch>` until packaging (step
  19) ships them, and a host's old builds are never removed. A host no
  project names any longer, a mistyped one included, stays connected (or
  retried every 30 s) until quit, so its daemon never reaches its idle exit.
  Keys typed while a host is away are dropped. The host's socket path
  (`~/.multishell-server/<id>/daemon.sock`) has to fit `sun_path`, so a home
  longer than about 55 bytes cannot serve. Two apps of one build on one host
  share its daemon, and the helper there answers to the last to connect. The
  New Remote Project sheet has no Tab between its fields, and like the other
  sheets was not clicked through on screen. A host whose ssh prompts (a
  password, a new host key) is unreachable, with ssh's refusal as the reason.
  Unproven from step 8's review: a connection that stops reading (a half-open
  ssh) blocks its session's broadcast, freezing the program and any other
  attach to it; a drop during attach can read as the pane closing, and a
  failed open leaves a remote pane blank with no retry; a new host daemon
  numbers sessions from 1 again, so a pane holding an old id could attach to
  another's; git events sent between a reconnect and its window-request round
  trip are dropped; a remote add refused for another host or a dropped
  connection alerts "not a repository"; a tab closed while its host is away
  leaves its shell running there; two aliases for one host installing at once
  share one `.partial` file.

- Groups and splits (9): file and All changes tabs are kept and saved but not
  drawn in a strip until step 12. The tab context menu's Move
  to New Group and Split items wait for menus (17), and Settings > Shortcuts
  for the keys (16). Under GNOME, Ctrl+Alt+← and → go to the desktop, not
  the group pair. Unchecked on screen, since no agent may drive the desktop:
  dragging a tab between strips, onto a band or a worktree row, dragging a
  divider, and the focus keys. Unproven from step 9's review: `reopened`
  sends Close to an exited session but its registry entry stays until its
  task removes it, so a second open of that pane in the window could find
  the closing entry and start a duplicate shell.
  The worktree header lands without Swift's play button (actions, step 16),
  worktree menu (17) and Files toggle (11), and draws no project icon kind
  or tint, as the sidebar does not yet.

- Agents (10): no Auto Rename menu item or Settings page for its agent, model
  and effort (16), and its failure reason is not shown in the window; a
  worktree with nothing to name is still offered the run, and a name landing
  while the row's rename field is open is not checked (no such field yet). No
  quit or close dialogs for a working agent: only the helper refuses (17). The
  New Worktree sheet has no agent or task fields. Notifications have no
  settings page (16) and default to all off; an unbundled macOS build posts no
  banners, and Linux shows no badge. No tooltip on Show all terminals or the
  worker chip's rows, and no accessibility labels. There is no clear for a
  worktree's own dot, as no row offers one yet. A hook payload nested past 128
  levels reports nothing (serde_json's limit, where Swift read 400). A helper
  path holding a backtick breaks the hook line under sh: fish keeps the
  backslash sh would need. The worker tooltip's ages can jump while open
  (unproven). Checked and left: a failed `FindAgents` is not asked again on
  its connection, but the daemon always answers it, falling back to its own
  environment, so it fails only as the connection drops, and each new
  connection asks again; `install-agent-hooks --print` fails only for an
  account with neither `$HOME` nor a passwd home, where no state folder and
  so no helper link exists for a hook to run. `Sessions::report` resolving a
  directory report's links on the caller's thread is unproven as a cost.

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
