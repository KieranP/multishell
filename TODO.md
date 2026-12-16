# Rust port: what remains

The goal and what binds it are in Docs/develop/rust-port.md. The app is rebuilt
in steps. Each step runs on macOS and Linux, passes lint and tests, and is
compared with the Swift baseline before the next begins. Each commit gets a
PROGRESS.md section of what it added, changed and fixed.

<details open>
<summary><b>Needs the owner</b></summary>

- The dark baseline: switch System Settings to Dark for one capture run, once
  the Swift debug build has its own bundle id.
- Tried by the owner on 2026-12-11: the tabs step works. Still to look at on
  screen: the traffic lights' place in the header band.
- Step 5 on screen: New Project's folder picker and its alert, the project
  menu's Remove Project and its prompt, dragging a project, the chevron.

</details>

<details open>
<summary><b>Building blocks</b></summary>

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

</details>

<details open>
<summary><b>Open issues to settle as their step lands</b></summary>

- Swift debug builds share `io.multishell.app` with the installed app; give them
  their own bundle id before any capture rerun. The Rust app must never share
  the installed app's identity or state either.
- `portable_name` counts chars where Swift counted graphemes, so a worktree name
  with combining marks gets a different debug file name.
- Five permission tests do nothing in the container, which runs as root.
- The OpenCode plugin's ~100 node tests need `nodejs` in the container.
- Ten grammars build from pinned archives, so a cold build needs the network.
- Docs/design/files/syntax-highlighting.md still names the `(?>` group and
  UTF-16 offsets; Swift's DiffHighlightingTests port with the diff model.
- Linux draws in DejaVu Sans; install the font the shots settle on (Inter or
  another) in the container.

</details>

<details open>
<summary><b>Left over from finished steps</b></summary>

Waiting for a later step:

- Menus and dialogs (17): shortcut overrides applied to menus and keys; the
  Split and Fetch items, quit and close dialogs for a working agent, the
  unsafe-paste confirmation.
- Settings (16): Auto Rename's agent, model and effort, notifications, keys.
- File tabs (12): the Files panel's file open and row menu items that open a
  file; the find text a search passes to its tab.
- Review, PR and CI pages (13, 14): a saved panel mode naming one shows Files.
- The terminal font and size from Settings reach panes; the file font reaches
  file tabs (12).
- File tabs (12): file and All changes tabs are kept and saved but not drawn;
  embedded repositories become change targets with their readers.
- The project sort override and the icon picker (16): 25 of Swift's icon names
  draw a bundled glyph, the rest the folder, as SF Symbols cannot be bundled.
- A Linux dock shows the badge only once packaging (19) installs
  `multishell.desktop`.
- The helper's commands not in this build exit 2; each is listed under the step
  that adds it.
- Spoken labels (9, 11, 12): a group's position, the drop bands, file and All
  changes tabs, Files, Changes and Search rows, and the diff's Changes rotor.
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

</details>

## Steps

Each step adds the helper requests its views need, so its comparison can set up
the fixture's state and shoot through `multishell` as Scripts/screenshots/
capture.sh does.

<details>
<summary>[x] 1. Boot</summary>

- [x] 1a. A GPUI window titled Multishell on macOS and Linux.
- [x] 1b. Quit on Cmd+Q or Ctrl+Q.

</details>

<details open>
<summary>[ ] 2. Tabs</summary>

- [x] 2a. Window chrome at Swift's sizes, from `metrics.rs`.
- [x] 2b. The tab strip: new, close, select, rename and drag reorder.
- [x] 2c. Overflow arrows and the no-tab placeholder.
- [x] 2d. The app saving a PNG of its own window.
- [x] 2e. The generic text field component.
- [ ] 2f. The window's 720 by 420 minimum and its frame kept across launches;
      `window full-screen`, `sidebar-width` and `panel-width`.
- [ ] 2g. The helper's `tabs list`, `show`, `rename` and `clear-status`.

</details>

<details open>
<summary>[ ] 3. Terminals through the daemon</summary>

- [x] 3a. The in-process daemon, its sessions and the pty per tab.
- [x] 3b. libghostty-vt on both sides, the daemon's copy as the truth.
- [x] 3c. Drawing, keys, selection, clipboard and scrolling in the pane.
- [x] 3d. zsh, bash and fish integration: OSC 7 directory, OSC 133 marks,
      titles from the shell.
- [x] 3e. The tab's state dot.
- [x] 3f. Cursor blink, IME and dead keys, mouse reporting, autoscroll,
      keybinds, config reload, wheel speeds, bracketed paste and the primary
      selection.
- [ ] 3g. Links: hover underlines, Cmd-click opens URLs, file paths with line
      and column, and OSC 8 links, by Swift's safe-kind rule.
- [ ] 3h. Find in a terminal's scrollback: a find bar per pane, match counts,
      next and previous, Cmd+F over a selection; `panes find`.
- [ ] 3i. Files and images dropped or pasted on a pane: quoted paths, or
      mentions when an agent holds it; promised files; a pasted image saved
      to the drops folder.
- [ ] 3j. The rest of Ghostty's behaviour: programs' clipboard reads and
      writes (OSC 52), secure keyboard entry, pointer shapes and hiding while
      typing, light and dark reports, right-click actions, and the keybind
      actions not yet mapped.
- [ ] 3k. Inherited mise and direnv state cleared at launch.
- [ ] 3l. The helper's `panes type`, `paste`, `key`, `read`, `wait`, `show`
      and `clear-status`.

</details>

<details>
<summary>[x] 4. Helper and socket</summary>

- [x] 4a. The `multishell-cli` crate.
- [x] 4b. The daemon serving the helper's socket in Swift's protocol.
- [x] 4c. Window requests forwarded to the app: `info`, `quit`,
      `window size`, `debug screenshot`, `tabs open`, `tabs select` and
      `config global set`.

</details>

<details open>
<summary>[ ] 5. Projects</summary>

- [x] 5a. The state directory, and the Swift state file loaded and saved
      unchanged.
- [x] 5b. Typed settings.
- [x] 5c. Add, remove and reorder projects in the sidebar; missing ones
      dimmed.
- [x] 5d. The projects filter, sort menu and removal prompt.
- [x] 5e. Project icons and tints for 25 of Swift's symbol names.
- [x] 5f. `projects add` and `projects list`.
- [ ] 5g. The no-selection placeholder, with New Project when there is no
      project; the project menu's Refresh and Reveal in Finder.
- [ ] 5h. The helper's `projects remove`, `move`, `expand`, `collapse`,
      `expand-hidden`, `collapse-hidden` and `refresh`, `sidebar`,
      `ui filter`, and `config global list` and `get`.

</details>

<details open>
<summary>[ ] 6. Worktrees</summary>

- [x] 6a. Worktrees listed per project from git, and selected.
- [x] 6b. The New Worktree sheet: project, Based-on, branch, agent and a task
      field of 3 to 8 lines.
- [x] 6c. Creation and removal, with hooks, ports, linked and copied files,
      and the submodule guard.
- [x] 6d. Each worktree with its own tabs.
- [x] 6e. The Hidden section, the worktree sort menu and inline rename.
- [ ] 6f. The helper's `worktrees clear-status`.

</details>

<details>
<summary>[x] 7. Git state</summary>

- [x] 7a. Status and line-count badges.
- [x] 7b. Ahead arrows and merged branches.
- [x] 7c. The watcher and paced reads, on the host's daemon.
- [x] 7d. Git found through the login environment and `xcrun`.

</details>

<details>
<summary>[x] 8. Remote hosts</summary>

- [x] 8a. `multishell daemon` over `ssh -T`, one long-lived daemon per host.
- [x] 8b. Sessions that outlive the connection, reattached on reconnect.
- [x] 8c. Install of the matching build, and removal of builds unused for 30
      days.
- [x] 8d. A host per project, with its design file. Every later step is
      checked on a local and a remote project, against the Linux container's
      sshd.

</details>

<details>
<summary>[x] 9. Groups and splits</summary>

- [x] 9a. Pane trees, saved.
- [x] 9b. Drag and drop of tabs and panes.
- [x] 9c. Drop bands.

</details>

<details open>
<summary>[ ] 10. Agents</summary>

- [x] 10a. Detection and launch.
- [x] 10b. Hooks, reports and workers.
- [x] 10c. Program status on rows and the banners.
- [x] 10d. Notifications and the dock or taskbar badge.
- [x] 10e. The Agents Dashboard.
- [x] 10f. Auto rename.
- [ ] 10g. The no-tabs placeholder's button per agent.

</details>

<details open>
<summary>[ ] 11. Files panel</summary>

- [x] 11a. The panel beside the tab area, its width saved, and its
      shortcuts.
- [x] 11b. The Files page: a tree with marks, dots, submodules and a row
      menu.
- [x] 11c. The Changes page, by Modified or Branch scope.
- [x] 11d. The Search page, through git grep on the host's daemon.
- [x] 11e. The helper's `files` commands and `ui menu PATH`.
- [ ] 11f. A row's line-count badge opening the Changes page; the header's
      Files toggle shown while the panel is shut.

</details>

<details open>
<summary>[ ] 12. File tabs</summary>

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
      Docs/develop/rust-port.md. Swift's covers: the Source and Rendered
      switch saved per tab, GitHub-flavoured Markdown with highlighted code
      and GitHub's heading ids, no page scripts, SVG as an image, worktree
      images, remote images through a public-address-only HTTPS client,
      links by the pane's rule, find and a saved scroll.
- [ ] 12i. File tabs:
  - [x] Selection and copy.
  - [x] A saved scroll.
  - [ ] The bar's overflow and actions menu.
  - [ ] The tab menu's Open in Editor, Reveal and Copy Path.
- [x] 12j. All changes:
  - [x] Reads near the screen only, stale rows kept until the new read.
  - [x] The sticky header, pushed up by the next.
  - [x] Sideways scroll per file, the axis kept for a whole gesture.
  - [x] Find over the rows shown, in Split the file on disk's side.
  - [x] Selection and copy within one file, find's match selected.
  - [x] The lit Changes row for the file at the top.
  - [x] The stepped change's box.
  - [x] The source line kept across Unified and Split, the selection and
        find's match with it.
  - [x] The bar menu, a failed Branch read's message.
- [x] 12k. The panel's `isShown` in helper listings and an All changes
      button.
- [x] 12l. The helper's `tabs open-file`, `open-all-changes`, `step` and
      `find`.
  - [x] `tabs open-file` and `tabs open-all-changes`.
  - [x] `tabs step`, and `ui switcher --choose` on a file row answered once
        it opens or is refused.
  - [x] `tabs find`.

</details>

<details open>
<summary>[ ] 13. Review</summary>

- [ ] 13a. Core: the comment model, kept in one review file per worktree,
      set aside when unreadable; sent comments dropped after a week.
- [ ] 13b. Comments on lines in file, diff and All changes tabs: the
      composer from a gutter drag or the text menu, cards with Edit, Delete
      and Dismiss, anchored by quoted text, with Pending, Lines changed,
      Sent and Outdated states.
- [ ] 13c. Comment counts on tab titles and Files and Changes rows; the
      panel's Review page, grouped by file, with Clear sent.
- [ ] 13d. Send handoff to an agent: a Markdown file in the drops folder and
      a mention pasted into the chosen agent's pane.
- [ ] 13e. The helper's `review add`, `list`, `clear` and `send`.

</details>

<details open>
<summary>[ ] 14. Services</summary>

- [ ] 14a. Core: `gh` and `circleci` run on the daemon in the login
      environment, their sign-in checks, the paced read schedule, and
      matching branches to pull requests by their published upstream.
- [ ] 14b. Pull request and CI glyphs on worktree rows, and the worktree
      menu's Open Pull Request and CI items.
- [ ] 14c. Create Pull Request: asking before pushing an unpublished branch,
      the push, then the host's new-PR page.
- [ ] 14d. The pull request page: summary, the merge path, checks, and the
      merge form with method, message, Merge When Ready and Cancel
      Auto-Merge.
- [ ] 14e. A merged pull request as proof for the merged badge and for
      worktree removal.
- [ ] 14f. The CI page through CircleCI: the latest run, workflows and jobs,
      failures and earlier runs.
- [ ] 14g. Send feedback to an agent: failing checks with their logs and
      unresolved review threads from the PR page, failed jobs from the CI
      page.
- [ ] 14h. The helper's `pr send`, `ci send`, `ui show pull-request` and
      `ci`, the `pullRequest` and `ci` fields of `worktrees show`, and
      `debug services stand-in` and `clear` for the fixtures.

</details>

<details>
<summary>[x] 15. Quick switcher. Merged from 2a974a8b</summary>

- [x] 15a. Cmd+P and Shift+Cmd+P, with scopes stepped by Tab.
- [x] 15b. Matching and ranking, with waiting agents lifted.
- [x] 15c. Recent worktrees, places, files and commands.
- [x] 15d. Choosing a row; a file row opens its tab.
- [x] 15e. `ui switcher` and `ui dismiss`.

</details>

<details open>
<summary>[ ] 16. Settings window. Merged from 2906780e</summary>

- [x] 16a. The window, its sidebar, form controls, a slider and saving.
- [x] 16b. General, Appearance and Terminal pages.
- [x] 16c. Worktrees, Agents and Notifications pages, with Auto Rename's
      agent, model and effort.
- [x] 16d. Shortcuts: recording, taken and reserved keys, resets.
- [x] 16e. Project pages, with the sort override and icon palette.
- [x] 16f. `ui show settings --page` and `debug screenshot --settings`.
- [x] 16g. Hooks, Actions and Integrations pages, in part.
- [x] 16h. Agent hooks rows per agent and Install CLI…, from the daemon's
      `agent_hooks`; the alerts for an agent settings file that will not
      parse or holds hooks it does not know.
  - [x] The daemon's `ReadAgentHooks` and `ChangeAgentHooks`; a row per
        agent with Add, Update and Remove, and an alert on a refusal.
  - [x] Show: the file as written, in a popover with Copy.
  - [x] Install CLI…, and the tool's state read from its link.
- [x] 16i. Actions' Keys column and drag reordering; the editor catalogue.
  - [x] The Keys column: keys recorded, cleared and judged in place, a name
        written on Return or on leaving its field.
  - [x] Drag reordering.
  - [x] The editor catalogue and its detection of installed editors.
- [x] 16j. The repository's `.multishell.json`: shared settings, trust,
      confinement and Export; `config project` `list`, `get` and `set`.
  - [x] Core reads the file in Swift's keys, a wrong type costing its key,
        with the digest of its bytes, and confines its directory and lists
        to the checkout.
  - [x] The trust question and its saved answer, the file read per project
        on the host's daemon and re-read as its mtime moves.
  - [x] Settings layering the trusted values under the user's wherever one is
        used; a create and a removal reading the file again as they use it.
  - [x] Each project page saying where a value comes from, with the trust
        card that changes an answer and the file's own actions.
  - [x] Export, keeping the file's unknown keys and carrying the answer.
- [ ] 16k. Settings odds and ends:
  - [x] Changed-shortcut counts in the sidebar; (i) popovers on click.
  - [x] Asking for notification permission as a toggle turns on, and the
        captions for not asked and refused.
  - [x] Integration tool status.
  - [ ] Integration repository-fit lines, from step 14's reads.
  - [x] The Global column's values as links to the All Projects page that sets
        them.
  - [x] The default branch's "Not detected" and "No branch to measure merges
        against", where it now says it is still looking.
  - [x] The worktrees left without a port block, named under the port fields.
  - [x] Font pickers: monospaced families apart from the rest, a missing font
        said, and Refresh.
  - [x] The icon palette's arrow keys and Return, and tooltips naming each icon
        and tint.
  - [ ] The icon picker's 14 named groups with a jump bar, once more glyphs are
        drawn than the palette's two rows.
  - [x] Shortcut recording showing held modifiers, and ended by a click
        elsewhere.
  - [x] Shells searched for on the login PATH, "not installed" for a missing
        login shell, and Refresh on a project's shell and agent.
  - [x] A project's agent flags hidden for a custom agent.
  - [x] The (i) on Hooks > Environment, and New Agent Tab's keys in the agent's.
  - [x] Removing a project returning to All Projects, not closing the window.
  - [x] The window opening on the workspace window's screen, and the search
        finding Theme files.
- [ ] 16l. The user themes folder watched and redrawn live, an alert for a
      theme file that will not read, and the example themes written.

</details>

<details open>
<summary>[ ] 17. Dialogs, alerts and menus</summary>

- [ ] 17a. A generic alert; the quit prompt while any terminal is live,
      unless Settings turns it off; the close prompt for a working agent;
      closing the window quits.
- [ ] 17b. The unsafe-paste confirmation.
- [ ] 17c. Swift's full menu bar: About with the commit, File, Edit, Find,
      View (Review pane, hidden files, the theme picker, Debug Tools),
      Terminal (splits, focus, tabs, Actions) and Window; the default keys
      not yet bound: New Worktree, New Project, New Shell Tab, New Agent
      Tab, Open in Editor and Review pane; `ui menu` with no path listing
      every item.
- [ ] 17d. The remaining dialogs and name fields, and `ui dismiss` for each;
      one question at a time, and a question raised from Settings shown in
      that window; the alerts Swift raises for the state file, a taken
      socket, a missing worktree folder, no port block left, too many open
      files, and a page the browser could not open.
- [ ] 17e. The detail header's worktree menu and Actions play button, and
      the board card's worktree actions.
- [ ] 17f. Open in Editor for worktrees and files: installed editors from
      the catalogue, terminal editors in an Editor tab, a custom command,
      file links from panes, and its alerts.
- [ ] 17g. Undo and redo in text fields.

</details>

<details open>
<summary>[ ] 18. Debug tools, drawn in the detail area</summary>

- [ ] 18a. Turning them on and off for the launch, from the View menu and
      `debug tools`; `info` reporting it.
- [ ] 18b. The sampler: CPU, memory, disk, wakeups, threads and frame rate,
      kept 15 minutes; processes matched to panes; the app's own memory by
      part, file tabs included.
- [ ] 18c. The log of git, `gh` and `circleci` runs on each host's daemon,
      the app's work tallies, marks, and the app log.
- [ ] 18d. Debug Info: the stall summary, range and Pause, the timeline
      charts, and the CPU, memory, app activity and CLI activity tables.
- [ ] 18e. Quick stats at the sidebar's foot.
- [ ] 18f. The helper's `debug info`, `samples`, `memory`, `git`, `mark` and
      `log`.

</details>

<details open>
<summary>[ ] 19. Packaging</summary>

- [ ] 19a. The macOS .app from the Makefile: icon, Info.plist with version,
      commit, the debug variant and privacy strings, licences, the helper in
      `Contents/Helpers`, and `make install`.
- [ ] 19b. Signing with a stable local identity, the hardened runtime and
      entitlements.
- [ ] 19c. The Linux binary and `multishell.desktop`.
- [ ] 19d. `multishell` builds for each OS and architecture a remote host
      may run.
- [ ] 19e. The app installing those builds over ssh.
- [ ] 19f. Launch: a second launch brings the running app forward; the app
      hands helper arguments to its helper and writes the `bin` and `cli`
      links; the open-file limit raised; `multishell open`.

</details>

<details open>
<summary>[ ] 20. Updating from the base and fetching</summary>

- [ ] 20a. Project Fetch: a timed `git fetch` with a spinner, its alerts,
      and a re-read; `projects fetch`.
- [ ] 20b. Merge from Base and Rebase onto Base from the row, header and
      card menus: the base's remote fetched, a question when an agent works
      or the branch is pushed, refusals by name.
- [ ] 20c. A stopped update: the row's conflict state, Abort with its
      prompt, and Send Conflicts To an agent.
- [ ] 20d. The helper's `worktrees update`, and stops in `worktrees show`.

</details>

<details open>
<summary>[ ] 21. Project actions</summary>

- [ ] 21a. Running an action in a tab from the play menu, Terminal >
      Actions, the quick switcher and its keys, with its run state shown.
- [ ] 21b. The restart prompt, asking before replacing a busy tab, the run's
      end reported and a shell taking the tab, and actions from an untrusted
      file held back.
- [ ] 21c. The helper's `actions list` and `actions run`.

</details>

<details open>
<summary>[ ] 22. Final comparison</summary>

- [ ] 22a. One fixture script that sets up every view through `multishell`.
- [ ] 22b. macOS shots, light and dark, against the Swift baseline.
- [ ] 22c. Linux shots against the macOS ones.
- [ ] 22d. Each difference fixed or recorded.

</details>

<details open>
<summary>[ ] 23. Docs</summary>

- [ ] 23a. README.md and COMPAT.md for the Rust app.
- [ ] 23b. REVIEW.md's Swift names replaced by the Rust ones.
- [ ] 23c. THIRD-PARTY-NOTICES.md listing the crates and grammars shipped.
- [ ] 23d. Docs/design and Docs/develop with no Swift left.

</details>
