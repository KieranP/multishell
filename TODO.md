# Rust port: what remains

The goal and what binds it are in Docs/develop/rust-port.md. The app is rebuilt
in steps, and an open box below is work still to do. A step is finished when it
runs on macOS and Linux, passes lint and tests, and matches the Swift baseline.

<details open>
<summary><b>Needs the owner</b></summary>

To decide:

- Whether CI installs the musl targets, so it builds the Linux helpers that
  remote hosts take.
- Whether `debug mark` may reach Instruments through a small `unsafe` file. The
  one safe crate builds a Swift package inside the app.

To look at on screen, as no test can show it:

- The traffic lights' place in the header band, and whether a double click on an
  empty part of it zooms the window and straight back.
- Live typing, key repeat, IME candidates, cursor blink, trackpad speed, left
  and right Option, and the pointer hiding while typing.
- Drags, sheets, menus, submenus, dialogs, scroll bars and the waiting pulse.
- A rendered page on a Mac: no white flash as it opens or the theme changes, a
  menu and a sheet over it, a divider and a tab dragged across it, pinch zoom,
  Space, arrows, Cmd+C, and Cmd+W with the page holding the keyboard. Say if a
  page ever stays blank: in one screenshot run of three its cover was still up
  four seconds after it opened, in all four page shots, for no cause found.
- A rendered page on Linux, opened from its button in Firefox and Chrome, one of
  them a snap.
- VoiceOver and Orca, starting with Rename and Show Modified Files on a worktree
  row.
- A log out with a shell open: it asks as the Dock's Quit does, which was seen
  on 2026-12-17, and Cancel calls the log out off.
- A sixth mouse button in a program that tracks the mouse, if a mouse has one.
- The Window menu beside the Swift app's: whether Swift's has Bring All to Front
  and, with Option held, Minimize All. Ours lists Minimize and Zoom.
- A `sudo` prompt in a Mac pane, as secure keyboard entry has never been on
  outside a test.
- The pull request and CI pages against real `gh` and `circleci` logins, a merge
  on a scratch repository first. Tests use scripts in their place.
- The project name's weight against SF Pro Medium.

To run once:

- The Swift baseline in Dark: System Settings in Dark for one run of
  `Scripts/screenshots/capture.sh`, which says how to give the Swift build its
  own bundle id first. It shoots the pull request page after its checks load
  too, which the light set missed.

</details>

<details open>
<summary><b>Open issues</b></summary>

None.

</details>

<details open>
<summary><b>Left as they are, with a reason</b></summary>

- Dialogs, sheets, menus and tooltips have no Swift shots: each is a window of
  its own, which the helper cannot shoot (Scripts/screenshots/MISSING.md).
- Promised files, as from Photos and Mail, are not taken on a drop. That would
  mean replacing methods of GPUI's own window class
  (Docs/design/terminals/paste-and-drop.md). Asked for upstream on 2026-12-17:
  <https://github.com/zed-industries/gpui/discussions/727>.
- Linux writes dates in the app's English with the locale's 12 or 24 hours, and
  numbers by a table of separators. Swift never ran there. A locale data crate
  would do it with no `unsafe`, for a few MB; worth it once the app is
  translated.
- A cold build needs the network, as grammars build from archives pinned by
  hash rather than kept in this repository.
- A worktree at a folder whose path is not UTF-8 is left out of the sidebar, as
  hook and session environments and branch names are text.
- The host socket path must fit `sun_path`, so a home over about 55 bytes cannot
  serve; two apps of one build on one host share its daemon.
- Keys typed while a host is away go nowhere, as remote-hosts.md binds.
- A minimized window reads as covered on Linux; GNOME takes Ctrl+Alt+arrows.
- Git config and ignore files draw as plain text, as no grammar crate for them
  takes our tree-sitter.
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
  read side of a drop during attach has no test.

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

<details>
<summary>[x] 2. Tabs</summary>

- [x] 2a. Window chrome at Swift's sizes, from `metrics.rs`.
- [x] 2b. The tab strip: new, close, select, rename and drag reorder.
- [x] 2c. Overflow arrows and the no-tab placeholder.
- [x] 2d. The app saving a PNG of its own window.
- [x] 2e. The generic text field component.
- [x] 2f. The window's 720 by 420 minimum and its frame kept across launches;
      `window full-screen`, `sidebar-width` and `panel-width`.
- [x] 2g. The helper's `tabs list`, `show`, `rename` and `clear-status`, and
      `help environment`, which lists what a pane's shell is given.
- [x] 2h. A double click on a header band zooming or minimizing the window, by
      the system's setting, in the main and Settings windows.
- [x] 2i. A double click on the sidebar's edge fitting it to its widest row.
- [x] 2j. Close Pane, Close Tab and Move Tab to New Group acting on a file or
      All changes tab in front, where they do nothing.
- [x] 2k. A file tab's tooltip with its path.

</details>

<details>
<summary>[x] 3. Terminals through the daemon</summary>

- [x] 3a. The in-process daemon, its sessions and the pty per tab.
- [x] 3b. libghostty-vt on both sides, the daemon's copy as the truth.
- [x] 3c. Drawing, keys, selection, clipboard and scrolling in the pane.
- [x] 3d. zsh, bash and fish integration: OSC 7 directory, OSC 133 marks, titles
      from the shell.
- [x] 3e. The tab's state dot.
- [x] 3f. Cursor blink, IME and dead keys, mouse reporting, autoscroll,
      keybinds, config reload, wheel speeds, bracketed paste and the primary
      selection.
- [x] 3g. Links, by Swift's safe-kind rule:
  - [x] Hover underlines and the hand; Cmd-click opens web and mail links.
  - [x] OSC 8 links to files, and file paths with line and column, `~`,
        `$HOME/`, `$PWD/`, a diff's `a/` and `b/`, or from the repository's
        root.
  - [x] The same while a program holds the mouse, bare file names too.
  - [x] A beep for a refused link.
- [x] 3h. Find in a terminal's scrollback: a find bar per pane, match counts,
      next and previous, Cmd+F over a selection; `panes find`.
- [x] 3i. Files and images dropped or pasted on a pane:
  - [x] Quoted paths, or mentions when an agent holds it, a name with a control
        character left out.
  - [x] A border on the pane under the drag. Promised files are left out: GPUI
        0.3.0 registers its window only for file names, so a drag of promises
        never reaches the app.
  - [x] A pasted image saved to the drops folder, which launch sweeps of files a
        week old.
- [x] 3j. The rest of what Ghostty does with input:
  - [x] Programs' clipboard reads and writes (OSC 52), light and dark reports,
        and the lock cursor at a password prompt.
  - [x] Secure keyboard entry at a password prompt, and by the
        `toggle_secure_input` key.
  - [x] Key releases, repeats and lone modifiers for the Kitty keyboard
        protocol, and focus reports (mode 1004).
  - [x] Pointer shapes, hiding while typing, right-click actions, and
        focus-follows-mouse.
  - [x] Option-drag selecting a rectangle.
  - [x] A click at the prompt moving the cursor there, and Shift-click extending
        a selection.
  - [x] Keybind sequences, chains and key tables, and the actions that act in a
        pane, such as `adjust_selection` and `write_screen_file`.
  - [x] Keybind actions for the app's tabs, splits and window, such as
        `close_surface`, `new_tab` and `goto_split`.
- [x] 3k. A pane's environment:
  - [x] Inherited mise and direnv state cleared at launch.
  - [x] The helper's folder first on `PATH`, kept there by
        `MULTISHELL_LEADING_PATH`, so `multishell` runs in a pane.
  - [x] `MULTISHELL_TAB_ID` and `MULTISHELL_APP_PID`.
- [x] 3l. The helper's panes commands:
  - [x] `panes show`.
  - [x] `panes type`, `paste`, `key`, `read` and `wait`.
- [x] 3m. The rest of what Ghostty draws:
  - [x] Images a program sends in the command itself, by the Kitty graphics
        protocol.
  - [x] Images a program names by file, temporary file or shared memory, in a
        local pane.
  - [x] A reattach keeping the main screen and scrollback under a full-screen
        program: libghostty's binary snapshot for every pane, pixels dropped,
        and compressed for a remote host.
  - [x] A reattach bringing back all of `scrollback-limit`, which the daemon
        keeps for each session and compresses.
  - [x] Images kept across a reattach: the newest with their pixels, up to 40
        MB here and 8 MB over ssh.
  - [x] Curly, double, dotted and dashed underlines, and overlines.
  - [x] Box-drawing, block and Powerline characters drawn to fill their cells.
- [x] 3n. The Ghostty settings Swift passed on and this build drops or reads
      without acting on:
  - [x] Background images and opacity, padding balance and colour. Alpha
        blending has no GPUI call.
  - [x] Bold and italic families, named styles, code point maps,
        `font-shaping-break` and the `adjust-` keys. Variations, synthetic
        styles and thicken wait for a GPUI call; engine-and-config.md says which.
  - [x] `cursor-opacity`, `cell-foreground` and the like as colours,
        `palette-generate`, `selection-clear-on-copy` and `key-remap`. `link`
        and the `search-` keys do nothing; engine-and-config.md says why.
  - [x] `term`, `title-report` and `enquiry-response`.
  - [x] `image-storage-limit`.
- [x] 3o. The terminal font and size from Settings > Appearance reaching panes,
      which draw at 13 points.
- [x] 3p. A terminal that cannot start closing its pane with an alert, where it
      stays blank.

</details>

<details>
<summary>[x] 4. Helper and socket</summary>

- [x] 4a. The `multishell-cli` crate.
- [x] 4b. The daemon serving the helper's socket in Swift's protocol.
- [x] 4c. Window requests forwarded to the app: `info`, `quit`, `window size`,
      `debug screenshot`, `tabs open`, `tabs select` and `config global set`.

</details>

<details>
<summary>[x] 5. Projects</summary>

- [x] 5a. The state directory, and the Swift state file loaded and saved
      unchanged.
- [x] 5b. Typed settings.
- [x] 5c. Add, remove and reorder projects in the sidebar; missing ones dimmed.
- [x] 5d. The projects filter, sort menu and removal prompt.
- [x] 5e. Project icons and tints.
- [x] 5f. `projects add` and `projects list`.
- [x] 5g. The no-selection placeholder, with New Project when there is no
      project; the project menu's Refresh and Reveal in Finder.
- [x] 5h. The helper's `projects remove`, `move`, `expand`, `collapse`,
      `expand-hidden`, `collapse-hidden` and `refresh`, `sidebar list` and
      `ui filter`.
- [x] 5i. The helper's `config global list` and `get`, and `set` for every key,
      where this build takes `themeID` and three panel keys.
- [x] 5j. A project git cannot read, its `.git` gone or damaged, dimmed with one
      alert, not only one whose folder is gone.
- [x] 5k. Removing a project stopping its running creates and hooks.

</details>

<details>
<summary>[x] 6. Worktrees</summary>

- [x] 6a. Worktrees listed per project from git, and selected.
- [x] 6b. The New Worktree sheet: project, Based-on, branch, agent and a task
      field of 3 to 8 lines.
- [x] 6c. Creation and removal, with hooks, ports, linked and copied files, and
      the submodule guard.
- [x] 6d. Each worktree with its own tabs.
- [x] 6e. The Hidden section, the worktree sort menu and inline rename.
- [x] 6f. The helper's `worktrees clear-status`.
- [x] 6g. A new branch from the trunk's remote branch tracking it, where every
      new branch is now made with `--no-track`.
- [x] 6h. Hooks started through the Shell setting's shell, global or the
      project's, not only `$SHELL`.
- [x] 6i. Remove Worktree greyed while its worktree is being made, removed,
      updated or still checked out by git, from the app or a terminal.
- [x] 6j. A worktree whose folder is missing, or does not answer within a
      second, refused with an alert when selected or opened.
- [x] 6k. Force Deletion offered again when the branch moved since the first
      refusal.
- [x] 6l. The create and removal pane: a failed hook's output selected and
      copied, and Cancel's tooltip saying what stopping does.
- [x] 6m. The New Worktree branch field keeping the caret and an input method's
      composition when it turns a character into `-`.
- [x] 6n. Hiding a project's first worktree leaving the Hidden section closed,
      and ending a rename of that row.

</details>

<details>
<summary>[x] 7. Git state</summary>

- [x] 7a. Status and line-count badges.
- [x] 7b. Ahead arrows and merged branches.
- [x] 7c. The watcher and paced reads, on the host's daemon.
- [x] 7d. Git found through the login environment and `xcrun`.
- [x] 7e. No change counts on a row while its tree is still being written, by a
      create, a removal or an add in a terminal.

</details>

<details>
<summary>[x] 8. Remote hosts</summary>

- [x] 8a. `multishell daemon` over `ssh -T`, one long-lived daemon per host.
- [x] 8b. Sessions that outlive the connection, reattached on reconnect.
- [x] 8c. Install of the matching build, and removal of builds unused for 30
      days.
- [x] 8d. A host per project, with its design file. Every later step is checked
      on a local and a remote project, against the Linux container's sshd.

</details>

<details>
<summary>[x] 9. Groups and splits</summary>

- [x] 9a. Pane trees, saved.
- [x] 9b. Drag and drop of tabs and panes.
- [x] 9c. Drop bands.
- [x] 9d. A click into a file or All changes tab, or on the empty part of a tab
      strip, focusing that group, so shortcuts act there.
- [x] 9e. A split tab's own symbol where no agent is at its prompt.

</details>

<details>
<summary>[x] 10. Agents</summary>

- [x] 10a. Detection and launch.
- [x] 10b. Hooks, reports and workers.
- [x] 10c. Program status on rows and the banners.
- [x] 10d. Notifications and the dock or taskbar badge.
- [x] 10e. The Agents Dashboard.
- [x] 10f. Auto rename.
- [x] 10g. The no-tabs placeholder: its title naming the worktree, a button per
      agent, and the caption that goes with them.
- [x] 10h. Banners playing the system's notification sound.
- [x] 10i. Auto Rename's failure banner titled "Auto Rename failed", and taken
      down by a click on the row's warning or a new run.
- [x] 10j. A board card's own Clear Status, above the worktree's actions.

</details>

<details>
<summary>[x] 11. Files panel</summary>

- [x] 11a. The panel beside the tab area, its width saved, and its shortcuts.
- [x] 11b. The Files page: a tree with marks, dots, submodules and a row menu.
- [x] 11c. The Changes page, by Modified or Branch scope.
- [x] 11d. The Search page, through git grep on the host's daemon.
- [x] 11e. The helper's `files` commands and `ui menu PATH`.
- [x] 11f. A row's line-count badge opening the Changes page under Modified, its
      filter cleared.
- [x] 11g. The header's Files toggle shown while the panel is shut.
- [x] 11h. Return in the Search field waiting for the typed text's results,
      where it now opens a line the last text found.
- [x] 11i. A search error selected and copied, and a tooltip with the whole of
      the panel footer's text.

</details>

<details>
<summary>[x] 12. File tabs</summary>

- [x] 12a. Text tabs with highlighting; the highlight crate back in `crates/`.
- [x] 12b. File reads through the host's daemon (protocol 9), for remote
      projects.
- [x] 12c. Opening from the Files panel by the daemon's rule; the shown file lit
      in the panel; the edge's double-click fit.
- [x] 12d. Diffs, unified and split, with word changes.
- [x] 12e. Find in a tab, taking the find text a search passes.
- [x] 12f. Image tabs, Before and After, capped at 3,072 pixels.
- [x] 12g. The All changes tab.
- [x] 12h. Rendered tabs, drawn by the system (owner's pick, 2026-12-17):
      WKWebView on macOS, the default browser on Linux. Blitz was built as far
      as a drawn page and taken out; Docs/develop/rust-port.md says why. Swift's
      covers:
  - [x] The page's HTML, built and tested: GitHub-flavoured Markdown with
        highlighted code, heading ids, footnotes, task lists and the tag filter.
  - [x] Blitz, its crates and their licence texts taken out, and Swift's page
        style and content policy put back.
  - [x] The link rule and the public-address-only HTTPS client.
  - [x] One Source and Rendered switch for every Markdown and SVG tab, saved
        with the settings; none on a notice or a deleted file.
  - [x] macOS: the page in a web view that follows its pane, with menus,
        popovers and dialogs above it, and no page scripts. `wry` was tried and
        left out: it resolves no relative link and cannot run our script with
        the page's off. Not yet seen on screen ("Needs the owner").
  - [x] macOS: worktree images through the daemon (`read_page_image`) and remote
        ones from public addresses alone (the one global `RemoteImages`), each
        on a scheme handler that drops a stopped task.
  - [x] macOS: the theme's colours and the file font, and pinch zoom.
  - [x] macOS: links by the pane's rule, with a beep for a refused one.
  - [x] macOS: find, with its bar and `tabs find`, and the scroll kept on the
        tab until quit.
  - [x] macOS: `debug screenshot` with the page in the shot, as GPUI's own
        capture leaves a hole where the web view is.
  - [x] The arrows, counts and Unified and Split switch off on a page, and
        `tabs step` refused there.
  - [x] Linux: a button that opens the page in the default browser, with its
        images, for a file on this machine or on a remote host. GPUI's
        `NativeView` is macOS only. Not yet tried with a real browser.
- [x] 12i. File tabs:
  - [x] Selection and copy.
  - [x] A saved scroll.
  - [x] The bar's overflow and actions menu.
  - [x] The tab menu's Reveal and Copy Path.
  - [x] The tab menu's and the bar's Open in Editor.
  - [x] A right-click menu on file and diff text, with Copy.
  - [x] Keys that scroll and select: Page Up and Down, Home and End, Cmd+Up and
        Cmd+Down, the arrows, and Shift with them.
- [x] 12j. All changes:
  - [x] Reads near the screen only, stale rows kept until the new read.
  - [x] The sticky header, pushed up by the next.
  - [x] Sideways scroll per file, the axis kept for a whole gesture.
  - [x] Find over the rows shown, in Split the file on disk's side.
  - [x] Selection and copy within one file, find's match selected.
  - [x] The lit Changes row for the file at the top.
  - [x] The stepped change's box.
  - [x] The source line kept across Unified and Split, the selection and find's
        match with it.
  - [x] The bar menu, a failed Branch read's message.
- [x] 12k. The panel's `isShown` in helper listings and an All changes button.
- [x] 12l. The helper's `tabs open-file`, `open-all-changes`, `step` and `find`.
  - [x] `tabs open-file` and `tabs open-all-changes`.
  - [x] `tabs step`, and `ui switcher --choose` on a file row answered once it
        opens or is refused.
  - [x] `tabs find`.
- [x] 12m. Find in file and All changes tabs: Cmd+F taking the selected text,
      and Shift+Return for the previous match.
- [x] 12n. A search line opening its file with that very match selected, by line
      and column, for a regular expression too.
- [x] 12o. The stepped change: its box kept across a re-read and dropped by a
      click elsewhere, and the arrows counting from what is in view.
- [x] 12p. All changes: Show Branch on an empty Modified tab; Open File beside
      an image's or a capped file's notice.
- [x] 12q. The tab's change dot for images, binary, too large, unreadable and
      empty new files.
- [x] 12r. A hidden tab's title struck, or not, as its file is deleted or comes
      back.
- [x] 12s. A beep when a click cannot open a file or a switcher row's place.
- [x] 12t. Scrollbars in the file lists, search results, file tabs and All
      changes; none is drawn in code, so check on screen.
- [x] 12u. A file in an embedded repository or submodule read against that
      repository, and read again as its git moves.

</details>

<details>
<summary>[x] 13. Review</summary>

- [x] 13a. Core: the comment model, kept in one review file per worktree:
  - [x] An unreadable file set aside with an alert, and one for a failed save.
  - [x] Sent comments dropped after a week; the file deleted with its worktree
        and kept when only its project leaves the sidebar.
- [x] 13b. Comments on lines in file, diff and All changes tabs:
  - [x] The composer, from the gutter's + or a drag down it, or Comment on
        Lines… in the text menu: Cmd+Return adds, Escape cancels, Save when
        editing.
  - [x] A draft kept while its tab is hidden or its layout changes; a second
        composer refused over unsaved text; closing the tab asking first.
  - [x] Cards with Edit, Delete and Dismiss, anchored by quoted text, in their
        To send, Lines changed, Sent and Outdated states, a stale one quoting
        the lines it was written on.
  - [x] A removed line's comment shown only under the scope it was written in.
  - [x] All of it in All changes, its folds held open two lines around a
        comment.
- [x] 13c. The Review page and the counts:
  - [x] Counts on tab titles, Files and Changes rows and All changes headers; a
        dot on the Review glyph while comments wait.
  - [x] Rows grouped by file, with their lines, state and (Branch) or
        (Modified); a click opening the tab at the card, outlined.
  - [x] The row menu's Delete or Dismiss, Clear sent, and the empty page.
- [x] 13d. Send handoff to an agent, shared with the pull request and CI pages:
  - [x] A Markdown file in the drops folder and a mention pasted into the chosen
        agent's pane, which takes the keyboard; Return is left to the user.
  - [x] One agent picker for the three pages, each agent with its tab and state,
        starting on the agent last focused.
  - [x] The footer: what was sent and to whom, no agent here, the pane closed,
        or the paste refused.
- [x] 13e. The helper's `review add`, `list`, `clear` and `send`, with
      `--removed`, `--sent`, `--to` and `--worktree`.

</details>

<details>
<summary>[x] 14. Services</summary>

- [x] 14a. Reads, on the host's daemon:
  - [x] `gh` and `circleci` found and run in the login environment, with their
        version and sign-in checks.
  - [x] Branches matched to pull requests by their published upstream.
  - [x] The schedule: every two minutes, every minute while a run or check is
        under way, only for projects in view and while the app is in front, and
        again on a push or a return to the front after 30 seconds.
  - [x] The last answer kept when a read fails, with its age and the reason.
  - [x] An integration switched in Settings acting at once: off drops the
        project's marks and pages, on reads straight away.
  - [x] The Integrations page saying a repository is not on the service or has
        no configuration.
- [x] 14b. Marks on worktree rows:
  - [x] The pull request glyph: open, draft, merged or closed, green only where
        it would merge now, red for changes requested, and a corner dot for
        conflicts or auto-merge.
  - [x] The CI glyph: passed, failed, running, on hold, cancelled or unknown,
        its ring still under Reduce Motion.
  - [x] A click opening the panel on that page; a tooltip with the title,
        state, CI outcome and a commit that is not the local tip.
  - [x] "Not updated since", "Not read yet" and "is not logged in" in the
        tooltip.
  - [x] The merged badge giving way to a shown pull request, and the order a
        crowded row drops its marks in.
  - [x] Spoken labels, and the spoken actions Show Pull Request and Show CI
        Runs.
  - [x] The worktree menu's Open Pull Request and CI items.
- [x] 14c. Create Pull Request, from the worktree's menu; the page's button
      comes with 14d:
  - [x] The question before a push, for a new branch, for commits the remote
        lacks and for a remote branch this one does not track.
  - [x] The push, then the host's new-PR page; the button off meanwhile.
  - [x] Alerts: branch not pushed, no remote, remotes or unpushed commits
        unknown, the page not opened.
- [x] 14d. The pull request page:
  - [x] Its tab in the panel's header, only while `gh` is installed; a saved
        page whose tool has gone showing Files.
  - [x] The card: number, title, state, branches and a link to the browser.
  - [x] Empty pages: no pull request (pushed or not, with Create), the trunk, no
        branch, not hosted, turned off, not read yet.
  - [x] Notes for a stale list and commits made since the pull request merged.
  - [x] Notes for stale checks and unread comments.
  - [x] The merge path: draft, conflicts, behind base, checks, review and rules,
        each with its hint, and Merge off while steps are left.
  - [x] Checks with Required tags and "2 of 4" counts, in lists that collapse,
        each opening in the browser.
  - [x] Review threads: author, file and line, Outdated and the comment's first
        lines, each opening in the browser.
  - [x] Its end: Remove Worktree once merged, Create Pull Request once closed or
        outgrown.
  - [x] The merge form: the repository's allowed methods, subject and message
        from GitHub's own, edits kept per method, Restore Default, rebase's
        note, and no merge rights or auto-merge said.
  - [x] Merge When Ready and Cancel Auto-Merge, the accepted state, the form
        closing when the head moves, and alerts for each refusal.
- [x] 14e. A merged pull request as proof for the merged badge, its tooltip and
      worktree removal. One outgrown by later commits, and `isOutgrown` in
      `worktrees show`, came with 14d.
- [x] 14f. The CI page, through CircleCI:
  - [x] Its tab in the panel's header, only while a new enough `circleci` is
        installed.
  - [x] The latest run: status, commit, subject, age, whether it ran on the
        local tip, and a link to the browser.
  - [x] The latest run's workflows and jobs, under a title that collapses them,
        each job opening in the browser.
  - [x] A failed job's report text, selectable, and Run output for text naming
        no job.
  - [x] Earlier runs, opening to their workflows, the newest of them on the card
        where the row has none newer.
  - [x] Empty pages: no runs, not pushed, no CI configuration, not hosted, no
        branch, turned off, not read yet.
- [x] 14g. Send feedback to an agent, with 13d's picker and footer:
  - [x] On the pull request page, a box per item and one per step, with a mixed
        state; failing required checks and threads start checked. "N to send" on
        a collapsed list, a sent mark that a click takes back, and Send.
  - [x] The same on the CI page, where failed jobs start checked.
  - [x] The text of a note with failing checks, the last 80 lines of their logs
        and unresolved review threads, and the reads behind it. No Send yet.
  - [x] The same for failed CI jobs with their report.
  - [x] A warning where the failure ran on another commit, and "Reading what to
        send" while logs are read.
- [x] 14h. The helper's commands. The `pullRequest` and `ci` fields of
      `worktrees show` came with 14a.
  - [x] `ui show pull-request` and `ci`.
  - [x] `debug services stand-in` and `clear` for the fixtures, on every host.
  - [x] `pr send`, with 14g.
  - [x] `ci send`, with 14g.

</details>

<details>
<summary>[x] 15. Quick switcher</summary>

- [x] 15a. Cmd+P and Shift+Cmd+P, with scopes stepped by Tab.
- [x] 15b. Matching and ranking, with waiting agents lifted.
- [x] 15c. Recent worktrees, places, files and commands.
- [x] 15d. Choosing a row; a file row opens its tab.
- [x] 15e. `ui switcher` and `ui dismiss`.
- [x] 15f. Commands left out while their menu item is greyed, with editing, Find
      and theme items left out and Show Hidden Files as Toggle Hidden Files.

</details>

<details>
<summary>[x] 16. Settings window</summary>

- [x] 16a. The window, its sidebar, form controls, a slider and saving.
- [x] 16b. General, Appearance and Terminal pages.
- [x] 16c. Worktrees, Agents and Notifications pages, with Auto Rename's agent,
      model and effort.
- [x] 16d. Shortcuts: recording, taken and reserved keys, resets.
- [x] 16e. Project pages, with the sort override and icon palette.
- [x] 16f. `ui show settings --page` and `debug screenshot --settings`.
- [x] 16g. Hooks, Actions and Integrations pages, in part.
- [x] 16h. Agent hooks rows per agent and Install CLI…, from the daemon's
      `agent_hooks`; the alerts for an agent settings file that will not parse
      or holds hooks it does not know.
  - [x] The daemon's `ReadAgentHooks` and `ChangeAgentHooks`; a row per agent
        with Add, Update and Remove, and an alert on a refusal.
  - [x] Show: the file as written, in a popover with Copy.
  - [x] Install CLI…, and the tool's state read from its link.
- [x] 16i. Actions' Keys column and drag reordering; the editor catalogue.
  - [x] The Keys column: keys recorded, cleared and judged in place, a name
        written on Return or on leaving its field.
  - [x] Drag reordering.
  - [x] The editor catalogue and its detection of installed editors.
- [x] 16j. The repository's `.multishell.json`: shared settings, trust,
      confinement and Export; `config project` `list`, `get` and `set`.
  - [x] Core reads the file in Swift's keys, a wrong type costing its key, with
        the digest of its bytes, and confines its directory and lists to the
        checkout.
  - [x] The trust question and its saved answer, the file read per project on
        the host's daemon and re-read as its mtime moves.
  - [x] Settings layering the trusted values under the user's wherever one is
        used; a create and a removal reading the file again as they use it.
  - [x] Each project page saying where a value comes from, with the trust card
        that changes an answer and the file's own actions.
  - [x] Export, keeping the file's unknown keys and carrying the answer.
- [x] 16k. Settings odds and ends:
  - [x] Changed-shortcut counts in the sidebar; (i) popovers on click.
  - [x] Asking for notification permission as a toggle turns on, and the
        captions for not asked and refused.
  - [x] Integration tool status.
  - [x] Integration repository-fit lines, from step 14's reads.
  - [x] The Global column's values as links to the All Projects page that sets
        them.
  - [x] The default branch's "Not detected" and "No branch to measure merges
        against", where it now says it is still looking.
  - [x] The worktrees left without a port block, named under the port fields.
  - [x] Font pickers: monospaced families apart from the rest, a missing font
        said, and Refresh.
  - [x] The icon palette's arrow keys and Return, and tooltips naming each icon
        and tint.
  - [x] Shortcut recording showing held modifiers, and ended by a click
        elsewhere.
  - [x] Shells searched for on the login PATH, "not installed" for a missing
        login shell, and Refresh on a project's shell and agent.
  - [x] A project's agent flags hidden for a custom agent.
  - [x] The (i) on Hooks > Environment, and New Agent Tab's keys in the agent's.
  - [x] Removing a project returning to All Projects, not closing the window.
  - [x] The window opening on the workspace window's screen, and the search
        finding Theme files.
- [x] 16l. The user themes folder watched and redrawn live, with a button to
      reload it, an alert for a theme file that will not read, and the example
      themes written.
- [x] 16m. The Default shell setting, custom path and project override starting
      the shells of new panes, where every pane runs `$SHELL`.
- [x] 16n. The differences 22e's sweep found:
  - [x] The Shortcuts page's questions and recorder keys, the empty search, the
        scope card's name, and `multishell.json` finding a project's Actions.
  - [x] Agent pop-ups, the flags field, greyed switches, blank pop-up titles,
        the Global column and the export's alert.
  - [x] Sizes, fonts and alignment, Copy's tick, and the Actions page's rows.

</details>

<details>
<summary>[x] 17. Dialogs, alerts and menus</summary>

- [x] 17a. A generic alert; the quit prompt while any terminal on this machine
      is live, which `multishell quit` skips; the close prompt for a working
      agent; closing the window quits.
- [x] 17a, rest. The close prompt for an unsent review comment.
- [x] 17b. The unsafe-paste confirmation.
- [x] 17c. Swift's full menu bar:
  - [x] Multishell: Services, Hide, Hide Others and Show All.
  - [x] Multishell: About with the version and the commit the build records.
  - [x] File: New Project, New Worktree, New Tab, New Shell Tab, New Agent Tab,
        Open in Editor, Close Pane and Close Tab.
  - [x] Edit: Cut, Copy, Paste, Select All, and Find's four items.
  - [x] Edit: Undo and Redo, with 17g.
  - [x] View: Show Hidden Files, the theme picker and full screen.
  - [x] View: the Review pane and its key.
  - [x] View: Enable Debug Tools, with 18a.
  - [x] Terminal: splits, pane and group focus, next and previous tab, Move Tab
        to New Group.
  - [x] Terminal: Actions, with 21a.
  - [x] Window: Minimize, Zoom and the open windows.
  - [x] Items greyed while they cannot act, and ticks on the pane, hidden files
        and theme items.
  - [x] Tab and pane commands acting on the tab in view wherever the keyboard
        is.
  - [x] Default keys for New Worktree, New Project, New Shell Tab, New Agent Tab
        and Open in Editor.
  - [x] Shortcut overrides from Settings applied to menus, tooltips and keys.
  - [x] `ui menu` with no path listing every item, and refusing a greyed one.
- [x] 17d. The remaining dialogs and name fields:
  - [x] `ui dismiss` for each, and `info` listing each with an alert's words.
  - [x] One question at a time, a click for a second beeping; a question raised
        from Settings shown in that window; one about a worktree closing when
        the worktree goes.
  - [x] State file alerts: unreadable and moved aside, unreadable and left, a
        link whose target is away at launch or goes later, and saves failing.
  - [x] Launch alerts: git not found, and another Multishell holding the socket
        or no socket at all.
  - [x] A second copy bringing the running one forward and quitting.
  - [x] Terminal alerts: too many open files, and no agent chosen for New Agent
        Tab.
  - [x] Worktree alerts: no port block left, and a repository with no commits.
  - [x] Removal refusals in Swift's words and from the catalogue, saying what to
        do next, where the daemon's own short English shows.
  - [x] A page the browser could not open, told on macOS alone.
- [x] 17e. The detail header's worktree menu, the board card's worktree actions,
      and a long branch name shortened from its prefix in the header and under a
      custom name.
- [x] 17f. Open in Editor:
  - [x] A worktree's menu opening it in an installed application, by its bundle
        id or its own command, with alerts for no editor chosen, one not
        installed and a command that fails.
  - [x] Terminal editors in an Editor tab, and a custom command with its alert
        for none written.
  - [x] Files, from panel rows, tabs and the notices of files a tab cannot show;
        with no editor chosen, in the system's text editor.
  - [x] File links in panes, through the same opening.
- [x] 17g. Undo and redo in text fields.
- [x] 17h. Spoken labels and actions, on VoiceOver and Orca:
  - [x] A group's position, the drop bands, file and All changes tabs.
  - [x] The worktree header, menus, text fields and placeholders.
  - [x] The find bar's match count.
  - [x] Files, Changes and Search rows, the diff's lines, a step to a change
        said in place of the Changes rotor, and the review cards in file tabs.
  - [x] The Review page's rows, with what takes each off the list, and its foot.
  - [x] Dashboard cards, with what each pane is, and columns, and each worker
        behind the worker chip.
  - [x] The quick switcher's name, headings and rows, each row said as the
        arrows reach it.
  - [x] Settings: the scope picker, sidebar rows, table headings, pop-up values,
        icons and tints, and the sheets' words and fields.
  - [x] Actions on rows: Rename, Show Modified Files and Clear Auto Rename
        Failure on a worktree, Rename on a tab.
  - [x] Move Up and Down on an action.
  - [x] The play button, its menu and its badge.

</details>

<details>
<summary>[x] 18. Debug tools, drawn in the detail area</summary>

- [x] 18a. Turning them on and off for the launch, from the View menu and
      `debug tools`; `info` reporting it.
- [x] 18b. The sampler, once a second, kept 15 minutes, off dropping every
      sample: CPU by thread, memory, memory pressure, disk, wakeups, threads,
      open files, peak memory, file events and frame rate; processes matched to
      panes; the app's own memory by part, file tabs included.
- [x] 18c. The log of git, `gh` and `circleci` runs on each host's daemon, the
      app's work tallies, marks, and the app log.
- [x] 18d. Debug Info, over the panes:
  - [x] The stall summary, the 1, 5 and 15 minute ranges, and Pause.
  - [x] Twelve tiles in Swift's order: Frame Rate, CPU, Memory, Memory Pressure,
        Wakeups, Disk, State Reports, CLI Activity, File Events, Threads, Open
        Files and Peak Memory.
  - [x] Split charts with legends, shaded stalls, and hitches, stalls and
        pressure in their own colours.
  - [x] One pointer line across every chart, the tiles reading that moment.
  - [x] CPU Breakdown: thread groups opening to their threads.
  - [x] Memory Breakdown: the app opening to its parts, a tab to its terminal
        and process tree, with Other processes and Total rows.
  - [x] App Activity: count, times and bytes written of state reports and saves.
  - [x] CLI Activity: runs, total, mean and slowest time, mean and peak memory,
        and where the slowest ran.
  - [x] Sorting by any column header, the caption naming the sort; empty tables
        said; columns stacked and tiles in one column where narrow.
  - [x] Spoken labels for tiles, rows, headers and quick stats.
- [x] 18e. Quick stats at the sidebar's foot: CPU, memory and disk a second,
      each with its last minute drawn, a click opening Debug Info.
- [x] 18f. The helper's `samples --follow`, `--count` and `--summary`,
      `log --follow`, `mark` also to Instruments, and the peak memory of a run
      on Linux.

</details>

<details>
<summary>[x] 19. Packaging</summary>

- [x] 19a. The macOS .app from the Makefile:
  - [x] Icon, Info.plist with the privacy strings and automatic graphics
        switching, licences, and the helper in `Contents/Helpers`.
  - [x] The version from a `vX.Y.Z` tag, else the commit's date; the build
        number, the commit with `-dirty`, and the copyright line.
  - [x] The debug variant from the worktree's name, with its own bundle id.
  - [x] `make release`, `make install`, `make clean` and
        `make signing-identity`.
- [x] 19b. Signing:
  - [x] With a stable local identity, else ad hoc, under the hardened runtime
        and with the entitlements.
  - [x] 10h's banner and its sound in the signed app, in front and behind, and a
        click opening its tab, seen by the owner on 2026-12-17.
- [x] 19c. The Linux binary and `multishell.desktop`.
- [x] 19d. `multishell` builds for each OS and architecture a remote host may
      run.
- [x] 19e. The app installing those builds over ssh.
- [x] 19f. Launch: a second launch brings the running app forward; the app hands
      helper arguments to its helper and writes the `bin` and `cli` links; the
      open-file limit raised; `multishell open`.
- [x] 19g. Ghostty's terminfo shipped, so a shell can run as `xterm-ghostty`
      where Rust says `xterm-256color`, and `GHOSTTY_RESOURCES_DIR` set for
      startup files that source Ghostty's integration.
- [x] 19h. The GitHub workflow running lint and tests, on macOS and Linux.

</details>

<details>
<summary>[x] 20. Updating from the base and fetching</summary>

- [x] 20a. Project Fetch: a timed `git fetch` with a spinner, its alerts, and a
      re-read; `projects fetch`.
- [x] 20b. Merge from Base and Rebase onto Base:
  - [x] The daemon's side: the checks behind each refusal but a working agent,
        the base's remote fetched, and the merge or rebase itself.
  - [x] From the row's menu, the base's remote fetched first. The header's and
        card's menus take both items with 17e.
  - [x] The row's spinner, its tooltip naming the step.
  - [x] A question when an agent works, or a rebase would rewrite a pushed
        branch.
  - [x] Refusals by name: uncommitted changes listed, a merge, rebase,
        cherry-pick, revert or `git am` stopped there, the branch moved, the
        base changed or gone, the index locked, and no remote.
- [x] 20c. An update stopped on conflicts:
  - [x] The daemon's side: the stop on the worktree's status, its paths, branch
        and mark read on request, and an abort of that one stop.
  - [x] The row's "Rebasing · 2 conflicts" in place of its counts, a warning
        glyph where cramped.
  - [x] Abort, asking where an agent is working.
  - [x] Send Conflicts To an agent here or a New Agent Tab, its pane then shown,
        and an alert where the paste fails.
  - [x] The setting that sends conflicts to the preferred agent in a new tab by
        itself, global and per project, and the `pane` `worktrees update`
        prints.
- [x] 20d. The helper's `worktrees update` with `--merge`, `--rebase`, `--force`
      and `--rewrite-pushed`, and stops in `worktrees show`.

</details>

<details>
<summary>[x] 21. Project actions</summary>

- [x] 21a. Running an action in a tab from the play menu, Terminal > Actions,
      the quick switcher and its keys:
  - [x] Running one from each, in a tab of its name that its next run takes.
  - [x] The detail header's play button, beside the worktree menu.
  - [x] The play menu: state and keys per row, a running dot on the button, the
        project's own actions apart from the file's, and Edit Actions….
  - [x] Keys taken from the panes only where the action is in force.
  - [x] The action's play mark on tabs, sidebar pane rows, board cards and
        switcher rows.
- [x] 21b. A run's life:
  - [x] The restart prompt, before replacing a tab still running something.
  - [x] The end reported, and a shell taking the tab.
  - [x] A rename followed by its open tabs and prompt; a removal letting them
        go.
  - [x] Actions from an untrusted file greyed, with Review and Trust….
- [x] 21c. The helper's `actions list` and `actions run`, with `--restart` and
      `--force`.

</details>

<details open>
<summary>[ ] 22. Final comparison</summary>

- [x] 22a. One fixture script that sets up every view through `multishell`.
- [ ] 22b. macOS shots, light and dark, against the Swift baseline.
  - [x] The app's medium weight and fixed-width face, the sidebar's dots, counts
        and names, names cut in the middle, a file header's and a review card's
        place, and the Settings window's controls.
  - [x] All changes' file boxes, unchanged lines it showed twice, review cards'
        gaps, and Settings' sliders, Same buttons and glyphs.
  - [x] Split, arrow, document and folder glyphs, the header's chevron, a split
        file's divider to the bottom, search matches' bands, and the small and
        greyed system button.
  - [x] A file's text on Swift's baseline; Settings' fields, greyed switches and
        pop-ups, its outlined lock, and a long path's start cut.
  - [x] CI report lines, Hooks rows, a group title's (i), and Settings' copy
        buttons, push buttons and switches at Swift's sizes.
  - [x] Every view in the Swift set laid over ours again: every Settings page
        and every main window view, most in both themes.
  - [x] The rendered Markdown and SVG tabs against theirs, in both themes.
  - [ ] The dialogs, popovers and open menus, of which the Swift set has no shot.
        The owner was asked on 2026-12-17 to take them by hand, into
        `.build/screenshots/swift-by-hand/`.
- [ ] 22c. Linux shots against the macOS ones.
- [ ] 22d. Each difference fixed or recorded.
- [x] 22e. A sweep for anything missed, area by area, against main's source, not
      only its shots: every view, menu item, setting, alert, key and helper
      command; each Docs/design rule; and each Swift test's behaviour. What is
      missing is built, or recorded with the reason it cannot be.
  - [x] Menus and the New Worktree sheet under the keyboard, how a failed hook
        ended, and what a project's row answers to.
  - [x] Creates and removals that can lose work or run a hook out of place.
  - [x] The sidebar's look, red alert buttons and the New Worktree sheet.
  - [x] The sidebar's and dialogs' wording: each of Swift's 1,377 strings is
        ours word for word but 49, and those were read by hand.
  - [x] `main`'s eda96a3d: a double click on a split's or tab groups' divider
        gives every pane or group of it an equal share.
  - [x] The create and remove pane's look, the header's play and ⋯ buttons while
        it shows, and the empty detail's New Project.
  - [x] Where the keyboard goes after a click, split, close or rename, a program
        failing at its start, and the switcher behind another app.
  - [x] A board card's git counts, project name and border, and the play menu's
        place and its runs' words.
  - [x] A pane opened out of sight starts its shell at once.
  - [x] How tabs, strips, dividers and panel edges move, and what a dragged tab
        lights.
  - [x] What is left of the switcher, and the Mac's editing keys in text fields.
  - [x] What is left of panes: an input method's window at the composed text,
        text composed over a hidden cursor, links and the pointer over a program
        holding the mouse, the Mac's double-click speed, joined emoji, colour
        reports and the keyboard lock. Characters committed in two halves stay
        lost, GPUI dropping them.
  - [x] Notifications, and which pane is seen while Settings or a field has the
        keyboard.
  - [x] The find bar's size and place, drawn over a pane's fade and ring, and
        Cmd+F and the menu's find items with the keyboard elsewhere.
  - [x] The worker list under the pointer, the Mac's Help menu and About panel,
        Copy and Paste greyed, actions beside a terminal's checkout, and Refresh
        asking the login shell again.
  - [x] How far a file's text scrolls sideways, Escape in the panel's fields, an
        ignored folder opened again, and a file header's buttons.
  - [x] The Files panel's and file tabs' look.
  - [x] A deleted or unreadable file's tab keeping its last text, a match past
        the right edge, and an image whose name is not its format.
  - [x] Where a step, a find match and a comment gone to land, a file's text
        before its colours, find by accent and case as Foundation's, tab stops,
        and what All changes counts.
  - [x] The helper's overview and help texts, `ui dismiss` refusing options, and
        `ui hide` with no view worded as Swift's.
  - [x] Requests refused over a minimized or covered window, `info` saying which
        is minimized and listing Settings, and `window size` sliding the window
        back onto its screen.
  - [x] `ui menu` on a missing folder answered with the alert's words, not by
        raising it.
  - [x] A fourth read of the areas the first three did not reach.
  - [x] When the panel and git are read, and Branch with no base or on a shallow
        clone.
  - [x] What launch selects, ports kept from a hook still running, and nested
        projects.
  - [x] Worktrees added from another machine on a share, a tag named like the
        base, an abort past a failing conflict read, the list after a branch
        moved, and merge verdicts gone stale.
  - [x] `ui switcher` on a command row, and it, `ui menu`, `actions run` or a
        request that selects a worktree or opens or moves a tab or pane finding
        an agent not installed, answered with the alert's words.
  - [x] A create answered with what its first tab or port block alerted, and
        that tab starting its agent though the worktree is out of view.
  - [x] A server a hook leaves running, a hook or command that exits 0 as its
        time runs out, and agents, editors and shells looked for on a PATH
        whose mount has stalled.
  - [x] A login shell or git found late, a `$SHELL` since removed, Gemini's
        system settings on Linux, and the helper's output to a reader that goes.
  - [x] Files that move while a search is running are searched again as it lands.
  - [x] The last tests: a search run again for an edit that leaves the counts
        alone, git reads writing nothing under `.git`, and the themes' contrast
        figures.
  - [x] What was left out because it needed `unsafe`: a Mac's graphics memory
        not mapped in and heap in use, the quit question from the Dock and at
        log out, mouse buttons past forward, and a key let go under Cmd.
        Promised files and a Linux locale's patterns stay out, with the reasons
        above.
- [ ] 22f. Speed and memory against the Swift release build on the same scratch
      state: launch, idle CPU, heavy terminal output and scrolling, a large
      diff, a large repository's panel and search, and many panes. Measured on
      2026-12-17 with both windows covered, Rust first: launch 0.14 s against
      0.24; 20 more tabs 97 MB against 200; a diff of 400 files open 98 MB
      against 208; a search of 60,000 files 0.7 s each.
  - [x] Heavy output read on a thread of its own: 534 MB of coloured lines at
        289 MB/s and 6.3 ms of CPU a MB, where it was 144 and 14.3. Swift's is
        294 MB/s and 4.6 ms. The rest is mostly the second parse, the price of
        the daemon (design/terminals/output.md).
  - [ ] One idle shell takes 0.13% of a core against 0.05%. The cause is not
        known; only the code has been read. Try first the daemon's look for a
        password prompt, five times a second for each session in view
        (`password_prompt.rs`). The cursor's blink stops while the window has no
        keyboard, as in that run. Measure again on a fresh release build, as
        that one is older than most of 2026-12-17's commits.
  - [ ] With the window in view: scrolling, frame times and the Files panel of a
        large repository, which Swift refuses to list while covered.
  - [ ] The static Linux helper against a glibc one on an idle machine, to
        settle its allocator (develop/build/helper-builds.md).
- [ ] 22g. What a fifth read of the Swift app found on 2026-12-17, each seen in
      both sources and none tried in the running apps:
  - [ ] A worktree is trashed or deleted as its removal question said. Ours
        reads the Trash setting again after the answer, so a switch while the
        question is up can delete what it said would be trashed
        (`worktrees/removal.rs`).
  - [ ] `projects add` refuses with the alert's words, such as no git or a host
        that cannot be reached. Ours says only that the path was not added
        (`window_requests.rs`).
  - [ ] A file or All changes tab chosen in the quick switcher opens its
        collapsed project, so its row shows (`Workspace::show_tab`).
  - [ ] The sidebar's list has a scroll bar, and so has the Agents Dashboard
        sideways where its columns do not fit.
  - [ ] The Settings scope menu scrolls. Ours runs off the window past about 27
        projects (`settings/sidebar.rs`).
  - [ ] The text of an agent hook's Show popover can be selected
        (`settings/agent_hooks.rs`).
  - [ ] `clipboard-codepoint-map` in the Ghostty file changes copied text, and
        `clipboard-write-limit-bytes` caps a program's write. Ours reads
        neither; CONFIG.md lists them once it does.
  - [ ] Under the sidebar's filter, Rename and going to a pane, file or worktree
        undo only a collapse made under that filter. Ours leaves the project
        open once the filter is cleared.
  - [ ] A project removed and added again starts with its Hidden section closed
        and not collapsed under the filter (`projects::remove_project`).
  - [ ] `config global set notifications.done true` asks for permission at once,
        as the toggle does. Ours asks at the first banner.
  - [ ] `preferredAgentID` and `preferredEditorID` set to `none`, and
        `defaultShell` to `login`, read back as `null`.
  - [ ] "No agent in this worktree" under a narrow panel has a tooltip with the
        whole text (`handoff/send_foot.rs`).
  - [ ] Not read this time: hook installation and the agents' own files, the
        session state rules, word diffs, highlighting past its language tables,
        dragging tabs, and the words of alerts and the helper's usage.

</details>

<details>
<summary>[x] 23. Docs</summary>

- [x] 23a. README.md and COMPAT.md for the Rust app.
- [x] 23b. REVIEW.md's Swift names replaced by the Rust ones.
- [x] 23c. THIRD-PARTY-NOTICES.md listing what ships, the crates and grammars
      through `crates.txt`.
  - [x] Phosphor Icons.
  - [x] The texts kept for Blitz's crates taken out with them (12h).
- [x] 23d. Docs/design and Docs/develop with no Swift left.
  - [x] dependencies.md.
  - [x] The rest of Docs/develop, and the Docs/DEVELOP.md table.
  - [x] Docs/design, where Swift is named only as the reason for a choice.

</details>

<details open>
<summary>[ ] 24. Last checks, before the port is called done</summary>

- [ ] 24a. The full test suites once more. On Linux, all 5,573 tests passed on
      2026-12-17 at abe53670; since then lint and the tests near each change
      have, last at fd3f70c4. On macOS the whole suite last ran after 17f; each
      merge since has run only the tests near it, 1,597 at c048d76b.
- [ ] 24b. Four tests that failed once on 2026-12-17 and passed when run again,
      with no cause found for any:
  - [ ] `a_newer_run_takes_the_place_of_the_one_before_at_once` timed out once
        in 15 runs. Perhaps it pushes before FSEvents is live.
  - [ ] `a_branch_whose_only_commit_is_a_merge_of_the_trunk_is_not_merged` got
        no verdict, so a git read failed or did not start.
  - [ ] `the_app_beside_the_helper_is_started_and_open_returns_once_it_answers`
        timed out after 30 seconds.
  - [ ] `each_command_asks_for_what_its_words_say` timed out after 30 seconds.
- [ ] 24c. The linker says the app's debug test binary holds more unwind data
      than its compact table can index. Check the release build does not say so.
- [ ] 24d. A code review and cleanup pass over the whole branch.
- [ ] 24e. The parked code deleted: `.build/wip/` and `.build/reference/`. The
      steps that would take from them have landed, but for 18c.

</details>

<details open>
<summary>[ ] 25. After the port: remote pull requests and CI read from here</summary>

A remote project's pull requests and CI read with this machine's `gh` and
`circleci`, as the owner asked on 2026-12-17. Today the project's host runs
them, so each host needs both installed and signed in, and neither updates while
its connection is down.

- [ ] 25a. Find how each tool is told its repository with no checkout here: `gh`
      takes `--repo`; `circleci` is not checked.
- [ ] 25b. The host still sends what only it has: remotes, branches, upstreams,
      tips, and whether a checkout has a CircleCI configuration. The last of
      them are kept while it is away.
- [ ] 25c. Pushing a branch and asking git what came after a merge stay on the
      host.

</details>

<details open>
<summary>[ ] 26. After the port: crates split out</summary>

The app's crate is 167,000 lines with its tests and compiles whole at any edit
(owner's yes, 2026-12-17). Time a rebuild after a one-line edit first and again
after each.

- [ ] 26a. The shared controls: `components` with `theme`, 10,700 lines, so the
      compiler holds the rule that a control knows no feature. They use 11 other
      modules, such as text sizes and wording, which move along or are passed
      in.
- [ ] 26b. `platform`, 2,900 lines: one crate with the macOS and Linux code side
      by side, so each call has one signature (owner's yes, 2026-12-17). It
      holds all the app's `unsafe`, which the app's crate can then forbid.
      Wording and error logging are passed in. After 26a.
- [ ] 26c. The window's terminal whole, parsing and drawing (owner's wish): the
      screen, selection, links, keys, fonts, Ghostty's settings and the grid's
      painters, 21,800 lines. The app keeps what ties a pane to its session,
      host, tab, alerts and menus, and passes in colours and sizes. After 26a
      and 26b, which it uses.
- [ ] 26d. `multishell-git` out of the daemon's crate: the 8,000 lines that run
      git and read its answers, which the daemon then uses (owner's yes,
      2026-12-17). The wire protocol carries git's types, so git may not use it
      back: `SessionExit` and `wire_path` move below both, and turning a git
      failure into a `RequestFailure` moves to the protocol. Running a program
      (`process`, `bounded_run`, `executable`, 950 lines) goes in a crate under
      git and the daemon, which both need it. It waits for none of the others.

The daemon's own screen stays in the daemon: a host with no display runs it, so
it can link nothing that draws. `multishell-webview` stays a crate: it alone may
reach the network.

</details>
