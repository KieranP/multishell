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
  `model/review*` and `choices`' display names. Its themes and words were
  dropped; the app has its own. Step 10 took `agents*`, `shared/agents*`,
  `shared/hooks*` and `integrations*`, and deleted `sessions*`, which nothing
  needed. Step 16j took `hex_digest.rs`; its parked copy can go.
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

- Menus and dialogs (17): shortcut overrides applied to menus and keys; the
  Split and Fetch items, quit and close dialogs for a working agent, the
  unsafe-paste confirmation.
- Settings (16): Auto Rename's agent, model and effort, notifications, keys.
- File tabs (12): the Files panel's file open, All changes button and row menu
  items that open a file; the find text a search passes to its tab.
- Review, PR and CI pages (13, 14): a saved panel mode naming one shows Files.
- The terminal font and size from Settings reach panes; the file font reaches
  file tabs (12).
- File tabs (12): file and All changes tabs are kept and saved but not drawn;
  embedded repositories become change targets with their readers.
- The repository's `.multishell.json` file lists reaching a create wait for
  16j's layering slice.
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
- File tabs read UTF-8, else Windows-1252, where Swift also guessed Shift-JIS
  and MacRoman; GPUI decodes no HEIC or ICNS and draws a GIF's first frame.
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

1. [x] **Boot.**
   - [x] 1a. A GPUI window titled Multishell on macOS and Linux.
   - [x] 1b. Quit on Cmd+Q or Ctrl+Q.
2. [x] **Tabs.**
   - [x] 2a. Window chrome at Swift's sizes, from `metrics.rs`.
   - [x] 2b. The tab strip: new, close, select, rename and drag reorder.
   - [x] 2c. Overflow arrows and the no-tab placeholder.
   - [x] 2d. The app saving a PNG of its own window.
   - [x] 2e. The generic text field component.
3. [x] **Terminals through the daemon.**
   - [x] 3a. The in-process daemon, its sessions and the pty per tab.
   - [x] 3b. libghostty-vt on both sides, the daemon's copy as the truth.
   - [x] 3c. Drawing, keys, selection, clipboard and scrolling in the pane.
   - [x] 3d. zsh, bash and fish integration: OSC 7 directory, OSC 133 marks,
         titles from the shell.
   - [x] 3e. The tab's state dot.
   - [x] 3f. Cursor blink, IME and dead keys, mouse reporting, autoscroll,
         keybinds, config reload, wheel speeds, bracketed paste and the primary
         selection.
4. [x] **Helper and socket.**
   - [x] 4a. The `multishell-cli` crate.
   - [x] 4b. The daemon serving the helper's socket in Swift's protocol.
   - [x] 4c. Window requests forwarded to the app: `info`, `quit`,
         `window size`, `debug screenshot`, `tabs open`, `tabs select` and
         `config global set`.
5. [x] **Projects.**
   - [x] 5a. The state directory, and the Swift state file loaded and saved
         unchanged.
   - [x] 5b. Typed settings.
   - [x] 5c. Add, remove and reorder projects in the sidebar; missing ones
         dimmed.
   - [x] 5d. The projects filter, sort menu and removal prompt.
   - [x] 5e. Project icons and tints for 25 of Swift's symbol names.
   - [x] 5f. `projects add` and `projects list`.
6. [x] **Worktrees.**
   - [x] 6a. Worktrees listed per project from git, and selected.
   - [x] 6b. The New Worktree sheet: project, Based-on, branch, agent and a task
         field of 3 to 8 lines.
   - [x] 6c. Creation and removal, with hooks, ports, linked and copied files,
         and the submodule guard.
   - [x] 6d. Each worktree with its own tabs.
   - [x] 6e. The Hidden section, the worktree sort menu and inline rename.
7. [x] **Git state.**
   - [x] 7a. Status and line-count badges.
   - [x] 7b. Ahead arrows and merged branches.
   - [x] 7c. The watcher and paced reads, on the host's daemon.
   - [x] 7d. Git found through the login environment and `xcrun`.
8. [x] **Remote hosts.**
   - [x] 8a. `multishell daemon` over `ssh -T`, one long-lived daemon per host.
   - [x] 8b. Sessions that outlive the connection, reattached on reconnect.
   - [x] 8c. Install of the matching build, and removal of builds unused for 30
         days.
   - [x] 8d. A host per project, with its design file. Every later step is
         checked on a local and a remote project, against the Linux container's
         sshd.
9. [x] **Groups and splits.**
   - [x] 9a. Pane trees, saved.
   - [x] 9b. Drag and drop of tabs and panes.
   - [x] 9c. Drop bands.
10. [x] **Agents.**
    - [x] 10a. Detection and launch.
    - [x] 10b. Hooks, reports and workers.
    - [x] 10c. Program status on rows and the banners.
    - [x] 10d. Notifications and the dock or taskbar badge.
    - [x] 10e. The Agents Dashboard.
    - [x] 10f. Auto rename.
11. [x] **Files panel.**
    - [x] 11a. The panel beside the tab area, its width saved, and its
          shortcuts.
    - [x] 11b. The Files page: a tree with marks, dots, submodules and a row
          menu.
    - [x] 11c. The Changes page, by Modified or Branch scope.
    - [x] 11d. The Search page, through git grep on the host's daemon.
    - [x] 11e. The helper's `files` commands and `ui menu PATH`.
12. [x] **File tabs.** All but rendered tabs.
    - [x] 12a. Text tabs with highlighting; the highlight crate back in
          `crates/`.
    - [x] 12b. File reads through the host's daemon (protocol 9), for remote
          projects.
    - [x] 12c. Opening from the Files panel by the daemon's rule; the shown file
          lit in the panel; the edge's double-click fit.
    - [x] 12d. Diffs, unified and split, with word changes.
    - [x] 12e. Find in a tab, taking the find text a search passes.
    - [x] 12f. Image tabs, Before and After, capped at 3,072 pixels.
    - [x] 12g. The All changes tab.
    - [ ] 12h. Rendered tabs through Blitz. Left out by the owner on 2026-12-11;
          Markdown and SVG open as Source meanwhile. The probe's findings are in
          Docs/develop/rust-port.md.
    - [ ] 12i. File tabs: selection and copy, a saved scroll, the bar's overflow
          and actions menu, and the tab menu's Open in Editor, Reveal and Copy
          Path.
    - [ ] 12j. All changes: reads near the screen only, find, sticky header,
          sideways scroll, the bar menu, the lit Changes row, the stepped
          change's box, the source line kept across Unified and Split, a failed
          Branch read's message.
    - [ ] 12k. The panel's `isShown` in helper listings and an All changes
          button.
    - [ ] 12l. The helper's `tabs open-file`, `open-all-changes`, `step` and
          `find`.
13. [ ] **Review.**
    - [ ] 13a. Core: the comment model, saved in the state file's shapes.
    - [ ] 13b. Comments on lines in file and diff tabs.
    - [ ] 13c. The panel's Review page.
    - [ ] 13d. Send handoff to an agent.
14. [ ] **Services.**
    - [ ] 14a. Core: the service model and the daemon running `gh`, paced.
    - [ ] 14b. GitHub: the pull request page, merge path and base updates.
    - [ ] 14c. CI: the checks page and its states on rows.
15. [x] **Quick switcher.** Merged from 2a974a8b.
    - [x] 15a. Cmd+P and Shift+Cmd+P, with scopes stepped by Tab.
    - [x] 15b. Matching and ranking, with waiting agents lifted.
    - [x] 15c. Recent worktrees, places, files and commands.
    - [x] 15d. Choosing a row; a file row opens its tab.
    - [x] 15e. `ui switcher` and `ui dismiss`.
16. [x] **Settings window.** Merged from 2906780e.
    - [x] 16a. The window, its sidebar, form controls, a slider and saving.
    - [x] 16b. General, Appearance and Terminal pages.
    - [x] 16c. Worktrees, Agents and Notifications pages, with Auto Rename's
          agent, model and effort.
    - [x] 16d. Shortcuts: recording, taken and reserved keys, resets.
    - [x] 16e. Project pages, with the sort override and icon palette.
    - [x] 16f. `ui show settings --page` and `debug screenshot --settings`.
    - [x] 16g. Hooks, Actions and Integrations pages, in part.
    - [ ] 16h. Agent hooks rows per agent and Install CLI…, from the daemon's
          `agent_hooks`.
    - [ ] 16i. Actions' Keys column and drag reordering; the editor catalogue.
    - [ ] 16j. The repository's `.multishell.json`: shared settings, trust,
          confinement and Export.
      - [x] Core reads the file in Swift's keys, a wrong type costing its key,
            with the digest of its bytes, and confines its directory and lists
            to the checkout.
      - [ ] The trust question and its saved answer, the file read per
            project on the host's daemon and re-read as its mtime moves.
      - [ ] Settings layering the trusted values under the user's, each page
            saying where a value comes from; a create re-confining on disk.
      - [ ] Export, keeping the file's unknown keys and carrying the answer.
    - [ ] 16k. Asking for notification permission; integration tool status
          lines; changed-shortcut counts in the sidebar; (i) popovers on click.
17. [ ] **Dialogs, alerts and menus.**
    - [ ] 17a. A generic alert, and the quit and close prompts for a working
          agent.
    - [ ] 17b. The unsafe-paste confirmation.
    - [ ] 17c. The Edit, Split and Fetch menu items and the rest of Swift's
          menus.
    - [ ] 17d. The remaining dialogs and name fields, and `ui dismiss` for each.
18. [ ] **Debug Info.**
    - [ ] 18a. Gathering the facts, on each host's daemon.
    - [ ] 18b. The window and its copy.
19. [ ] **Packaging.**
    - [ ] 19a. The macOS .app from the Makefile, with icon and plist.
    - [ ] 19b. The Linux binary and `multishell.desktop`.
    - [ ] 19c. `multishell` builds for each OS and architecture a remote host
          may run.
    - [ ] 19d. The app installing those builds over ssh.
20. [ ] **Final comparison.**
    - [ ] 20a. One fixture script that sets up every view through `multishell`.
    - [ ] 20b. macOS shots, light and dark, against the Swift baseline.
    - [ ] 20c. Linux shots against the macOS ones.
    - [ ] 20d. Each difference fixed or recorded.
21. [ ] **Docs.**
    - [ ] 21a. README.md and COMPAT.md for the Rust app.
    - [ ] 21b. REVIEW.md's Swift names replaced by the Rust ones.
    - [ ] 21c. THIRD-PARTY-NOTICES.md listing the crates and grammars shipped.
    - [ ] 21d. Docs/design and Docs/develop with no Swift left.
