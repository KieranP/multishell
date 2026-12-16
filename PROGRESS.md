# Rust port: progress

Each commit on the rust branch, oldest first: what it added or changed, and the bugs it fixed.

<details>
<summary>987cfba2 Remove the Swift app ahead of the Rust rewrite</summary>

- Removed the Swift sources and tests, the SwiftPM manifest and lockfile, and the Swift CI workflow
- Removed the swift-format and SwiftLint configs, the Makefile and the scripts only Swift used
- The Swift app stays on main as the reference for what the app does

</details>

<details>
<summary>b81840b5 Boot the Rust app in a GPUI window on macOS and Linux</summary>

- Cargo workspace whose `crates/multishell` opens a GPUI window titled Multishell
- Quit in the app menu and on Cmd+Q, Ctrl+Q on Linux
- `make build`, `test`, `lint` and `format`, the same on macOS and Linux
- `make test` runs in the write sandbox with no login shell
- `Scripts/linux-run.sh` runs any command in a Debian container on the podman VM, with Xvfb
- The container holds GPUI's libraries, Zig, git and the shells zsh, bash, fish, tcsh, ksh and dash

</details>

<details>
<summary>4b67ce19 Draw the window's chrome and a working tab strip</summary>

- Sidebar, header band, tab strip and no-tab placeholder at Swift's sizes in its default dark theme
- Tabs open, close, select by click, Ctrl+Tab and Cmd+1 to 9, rename in place and reorder by drag
- The tab strip fits and scrolls by Swift's TabStripLayout rules
- The app saves a PNG of its own window without taking focus, through `MULTISHELL_SCREENSHOT`
- Window shots use Metal offscreen on macOS and X11 GetImage under Xvfb
- `Scripts/screenshots/` with `rust.sh`, `capture.sh` and `fixture.sh` for shot comparisons
- Theme, metrics and words modules carrying Swift's theme files, sizes and Fluent catalogue
- `components/` for reusable controls
- The Linux container builds with line-table debug info and two jobs, as full debug info ran out of memory

</details>

<details>
<summary>7967b31c Plan a per-host daemon and record the port's decisions so far</summary>

- The plan says what runs where, the protocol, and how status and file events reach the app
- Recorded decisions on Blitz for rendered pages, state paths and path ids, and the JSON encoder
- Recorded decisions on our own controls over gpui-kit, chrome sizes, Linux fonts and screenshots

</details>

<details>
<summary>becac7f8 Make the text field a generic component</summary>

- `make run` starts the app from the working tree
- The text field's owner chooses whether it takes focus when made and commits when it loses focus
- The text field reports every edit, for fields that act as the text changes

</details>

<details>
<summary>b865e6a7 Bring PORT, TODO and PROGRESS up to date with the port so far</summary>

- Docs only

</details>

<details>
<summary>8c30366a Remove ThirdParty and the scripts that built from it</summary>

- Removed ThirdParty/, with the Ghostty submodule and the Ghostty and tree-sitter patches
- Removed `Scripts/build-ghostty.sh`, `Scripts/fetch-grammars.sh` and `.prettierignore`
- libghostty-vt comes as a git dependency, and patch 0002's fix is made on our side
- The highlight crate pins its own grammars

</details>

<details>
<summary>9e99fd0c Run each tab's shell through an in-process terminal daemon</summary>

- `crates/multishell-daemon` runs each tab's login shell in a pty with a libghostty-vt per session
- The app speaks the daemon's framed protocol over an in-process duplex, as a remote host will over ssh
- A pane attaches with a VT snapshot, then draws the stream with its own libghostty-vt, glyph by cell
- Keys go through libghostty's encoder and the user's Ghostty keybinds
- Selection, copy, bracketed paste, scrollback and resize
- JetBrains Mono embedded, as Swift drew with it
- Window shortcuts add Shift on Linux, so Ctrl+W and Ctrl+T reach readline
- Fixed: Cmd character keybinds never fired
- Fixed: A request after a hang-up waited forever
- Fixed: A paste over 16 MiB dropped every session
- Fixed: Dropping the client left its shells running
- Fixed: Wide or combining text got the wrong underline width

</details>

<details>
<summary>6f3af54b Show each shell's title, directory and command state on its tab</summary>

- The daemon writes the zsh, bash and fish integration files into a private temporary folder
- It starts zsh through `ZDOTDIR`, bash with `--init-file` and fish with `-C`
- It reads each shell's OSC 133 marks, OSC 7 directory, titles and bell itself
- Each session keeps its title, directory and state, Working, Done or Failed, sent to the app as events
- A tab's glyph carries Swift's corner badge, an orbiting arc, a dot or a square, by `state_dot_scale`
- Looking at the pane clears Done, and a click on the badge clears any state
- A tab shows the user's name, else the shell's title less any agent glyph, else the directory
- Swift's shell script tests, ported to `shell_integration/script_tests/`
- `shell-state.png` in `Scripts/screenshots/rust.sh`, a zsh tab showing a failed `false`
- bash writes its own `133;D` and runs its hooks for the marks with no helper
- Fixed: On macOS a session's program had no controlling terminal, so fish refused to start and zsh ran with none
- Fixed: The controlling-terminal test passed only because sh takes the terminal itself
- Fixed: A directory report naming another machine, such as fish over ssh, read as a local path
- Fixed: One shell-state test read a stale copy and could not fail
- Fixed: Core's three key-order tests now sort what they read; no state file was affected

</details>

<details>
<summary>6391ea71 Answer the multishell helper on each host's daemon socket</summary>

- `crates/multishell-cli` builds the `multishell` helper, speaking Swift's socket protocol byte for byte
- Cargo names it `multishell-cli`, since macOS folds case and the app's `Multishell` shares its folder
- Help and usage, `--version`, `info`, `quit`, `window size` and `debug screenshot`
- `tabs open` and `select`, and `config global set themeID`
- The shell reports `state`, `command-started`, `command-finished` and `relay`
- Every other Swift command exits 2, naming itself as not in this build
- The daemon serves the socket in this build's state folder and sends each report to its pane's session
- The daemon forwards what only a window can answer to the app, which answers in `window_requests.rs`
- Waiting shows as a ring around the tab's dot
- A tab can run a command through its shell, which then stays at a prompt
- Quitting shuts the daemon down, removing the socket and the shell-integration folder
- `make run` builds the helper first, so bash and fish report too
- Fixed: The bash relay held lines in Rust's stdin buffer while its shell lived
- Fixed: Socket errors read "(os error 2)" where Swift wrote "(2)"
- Fixed: `--version extra` pointed at `help --version`
- Fixed: On Linux a report to an app whose listen queue was full hung past its timeout, as connect gave EAGAIN
- Fixed: A script test wrote to fd 62 from dash, which takes no fd above 9, and failed on Linux
- Fixed: A script test had zsh connect to a socket nobody accepted, which hung the Linux run for an hour

</details>

<details>
<summary>273cfe87 Load the Swift state file and list its projects in the sidebar</summary>

- `crates/multishell-core` joins the workspace with the model, the store and the Swift-exact JSON encoder
- The app loads the state file at launch and saves it after each change, in order, off the UI thread
- A state file the Swift app wrote loads and saves back byte for byte; settings are typed
- The sidebar lists projects at Swift's sizes
- Add a project through the folder picker, which takes the repository's main worktree
- A folder in no repository gets Swift's alert
- Remove a project through its right-click menu and a confirmation
- Reorder projects by dragging, with Swift's insertion line, and collapse one by its chevron
- A project whose folder is gone is dimmed with a question-mark badge
- The host's daemon says what a folder is through git (`FolderKind`)
- `projects list` and `projects add` in the helper
- The daemon's copy of the JSON encoder gave way to core's
- A theme set through the helper is saved
- Fixed: Written files were 0600 where Swift's were 0644, so a state or `.multishell.json` file was unreadable
- Fixed: A save widened a state file the user had made private; it now keeps the file's mode, as Swift did
- Fixed: A `null` setting set the whole state file aside where Swift read it as absent
- Fixed: The words audit missed a `t!` call that rustfmt had wrapped after its parenthesis

</details>

<details>
<summary>161bf58d List, create and remove worktrees with their hooks (step 6)</summary>

- The daemon lists a project's worktrees from git, and each worktree has its own tabs
- Add a worktree on a new or existing branch, at the default branch or a named start
- Remove a worktree to the Trash or deleted, by the setting, deleting its branch last
- The four hooks run through the login shell with Swift's variables, folders, timeout and Cancel
- Worktrees, names, hidden ones and port blocks kept in the state file, refreshed at launch and on add
- Worktree rows with a state dot, the name with its prefix dimmed, and a tab count
- The selected worktree's tab rows, and a footer counting worktrees and terminals
- The New Worktree sheet, from the project row's + and the row menus, in Swift's words
- The Remove Worktree prompt in Swift's words, including Force Deletion
- A create or removal shows its stage in the detail pane; a failure holds the hook's output until Dismiss
- Tab titles name a directory from the worktree's root (ShownPaneTitle)
- `worktrees list`, `add`, `remove`, `show`, `rename`, `select`, `hide` and `unhide` in the helper
- `tabs open` takes any worktree
- Fixed: A branch was kept when the project's checkout was detached
- Fixed: Adding a worktree that was already there answered with it instead of git's refusal
- Fixed: A failed stage's row showed the busy orbit rather than the failure
- Fixed: A hook's child that ignored the hang-up outlived Cancel and the timeout once its shell had ended
- Fixed: A failed post-delete hook still let the branch be deleted; it is kept now, and the notice says so
- Fixed: The repository's default branch could be deleted when origin named one other than main or master
- Fixed: A refused Force Deletion said nothing
- Fixed: `worktrees add --existing` of a tag or commit reported failure for the worktree it made
- Fixed: On Linux, folders differing only in case compared equal
- Fixed: On Linux, a Trash entry with no info file made a removal delete outright
- Fixed: The sheet's backdrop let clicks through to the rows under it
- Fixed: The removal prompt offered to delete the branch git names as the default
- Fixed: A create or removal with no hook set did not start at git's step
- Fixed: A taken branch or an already listed path is now refused before the pre-create hook, in Swift's words
- Fixed: The post-create hook held the sheet and the helper's answer; it now runs on in the pane
- Fixed: Force Deletion now forces only while the branch is at the tip git refused, else `-d` judges again
- Fixed: Cancel now stops a hung `git worktree add` or its index settle and takes back what it made

</details>

<details>
<summary>51f635cd Show each worktree's git state, read and watched by its daemon (step 7)</summary>

- The daemon reads `git status` with line counts, within Swift's caps and memo
- Ahead and behind counts, and ↑ past the default branch for a branch with no upstream
- One ref scan gives the default branch and each branch's last commit
- Merged-branch verdicts from the reflog, patch ids and a gone upstream, in Swift's order
- A watcher on each worktree and common `.git`, through FSEvents and inotify, routing changes as Swift did
- The watch skips changes git ignores, paces reads by cost and reads only wanted rows while in front
- A sixty-second round, five seconds on a shared volume, with git run under Swift's forced config
- The app sends the watch an order whenever the workspace or the front window changes
- Watch events for row statuses, branches, merges, a project going and coming back, and checkouts
- Worktree rows draw the lock, the merged glyph and `+N −M ~K ↑a ↓b`, dropping badges in Swift's order
- The removal prompt adds the merge note and leads with Remove with Branch for a proven merge
- `worktrees show` reads git first and adds `status`, `isStatusFresh`, `merge`, `mergedInto` and `lastCommit`
- Swift's read caps, four branch scans and eight status reads at once, shared across the watch
- MergeReadLog's 2 s budget for re-asking moved verdicts, never-read branches first
- A project going missing and coming back is caught by the watch, not only at launch
- A cramped worktree name gives up its prefix before its leaf, as Swift's BranchNameText did
- A cramped row keeps `abc…` of the name in the monospaced face before a badge drops
- Fixed: The trunk row and the removal prompt read the default branch as typed, so `origin/develop` missed `develop`
- Fixed: Each project's merge reads had a width of eight of their own instead of one shared width
- Fixed: A project missing when first watched never had its git directory found when it came back
- Fixed: With no git on the daemon's `PATH`, a due branch scan woke the watch at once forever
- Fixed: A folder that could not be watched was recorded as watched and never tried again
- Fixed: A fetch in a linked worktree that found nothing re-read every row of the project
- Fixed: A read begun before a worktree was forgotten could still count after a later read had failed

</details>

<details>
<summary>ccac57b3 Run projects on other hosts through a daemon reached over ssh (step 8)</summary>

- `multishell daemon` serves one host's daemon on `daemon.sock` beside its build
- The host daemon keeps its shell integration there, 0700 and emptied at start
- The host daemon ends ten idle minutes after its last connection and last running program
- `daemon --stdio` relays ssh's streams to it, starting it in a session of its own where none listens
- The app reaches a host with `ssh -T` in batch mode and probes `uname` and the builds there
- The app copies its build to `~/.multishell-server/<id>/multishell` when missing, named by its sha256
- A build for another system comes from `multishell-<os>-<arch>` beside the app
- A dropped connection reconnects at once, then after 1 s doubling to 30 s
- The New Remote Project sheet from the header's globe, and `projects add --host`
- The project row names its host and says connecting, copying or unreachable, with ssh's words on click
- Worktrees, hooks, ports, git state and terminals route to the project's host
- Panes reattach to their session after a drop, and remote shells keep running when the app quits
- The host's helper answers through the app that connected last
- Protocol 4 carries paths as a string when UTF-8, else as bytes
- The pre-delete hook's folder check runs on the daemon
- A remote project is watched and checked for missing by its host's daemon
- The long-lived daemon's integration folder moved out of `/tmp`
- Fixed: A frame that could not be encoded panicked; now only its request fails
- Fixed: git's paths are read as bytes, where an untracked non-UTF-8 file counted 0 lines
- Fixed: A relative `PATH` entry gave ssh as a relative path, which failed once the spawn changed directory
- Fixed: On Linux the relay's splice held a lock that hung sshd's write, so the hello never passed
- Fixed: A shutdown request left a host daemon serving
- Fixed: A copy cut short was installed as the build, leaving the host unreachable; the length is now checked
- Fixed: A `~` worktree folder setting led to this machine's home for a remote project
- Fixed: A host whose last project was removed was never sent an empty order and kept watching it

</details>

<details>
<summary>4e1b3f3a Split tabs into panes and groups, and save them (step 9)</summary>

- Split a tab right or down from strip buttons, Cmd+D and Cmd+Shift+D, or Ctrl+Shift+D and Ctrl+Alt+D
- Dividers drag between panes and between groups, down to 80 points a side
- A tab dragged onto a band down a group's edge makes a group on that side
- Tabs drag between groups with an insertion line, and onto a worktree row of the same host
- Pane and group focus keys walk in reading order and wrap
- The focused pane has the ring, and the others fade by the theme's inactive pane opacity
- Sidebar pane rows carry the split badge
- Tabs, panes and groups kept by the core store and saved to the state file as Swift wrote them
- A pane's id is its daemon session's, so a relaunch reattaches to a remote program still running
- The worktree header shows the project, worktree name, branch and folder at Swift's sizes
- `panes split`, `select` and `close`, `tabs close`, `move` and `resize`, and `worktrees resize-groups`
- Core module `store/tabs`, and the app's `window_requests/pane_requests`
- The app's `tabs/` modules `group_view`, `navigation`, `open_panes`, `split_drag`, `split_math`, `tab_drag`
- The `split_divider` and `empty_drag_preview` components
- The app's own tab list gave way to the core store
- The strip's buttons follow the tabs, as Swift's do, rather than sitting at the strip's far end
- The workspace settles areas, panes and focus when the store or a stage changes, not in `render`
- The line measure moved from the sidebar to `text_width.rs`
- Fixed: `tabs move --worktree` could move a tab to a worktree on another host, where its shell does not run
- Fixed: A worktree selected while its stage ran never got its tab area once the stage ended
- Fixed: `worktrees list` counted panes as `tabCount`
- Fixed: A strip's split button in an unfocused group left the keyboard in the other group
- Fixed: A tab moved to another worktree did not bring that worktree into view
- Fixed: A divider drag ended after a pane closed could save its weights onto another split
- Fixed: `tabs move X --before X` was refused where Swift answered done
- Fixed: `panes split` refused an agent before a missing tab
- Fixed: A selection change on a hidden macOS window opened no first tab, where Xvfb's did

</details>

<details>
<summary>2a2f4906 Draw the Rust app's data flow as D2 diagrams</summary>

- D2 sources with rendered SVGs for the paths the daemon and architecture docs describe in prose
- Hosts and processes, with the in-process daemon, ssh relay and helper socket
- Terminal bytes through attach, output, keys, resize and exit
- Agent status from hooks and OSC 7501 to the rows, board and banners
- Git state through the watch order, paced reads and the events they send
- Window requests, the helper's asks only an app answers

</details>

<details>
<summary>85001470 Track agents on each host and show them in rows, banners and a board (step 10)</summary>

- Each host's daemon keeps every session's agent state, with Swift's SessionStates rules ported whole
- Agent reports, workers and their roster, OSC 7501 program holds, pid polls and failed-worker sweeps
- A report naming only a directory marks the deepest watched worktree
- The app draws the summary it is sent, with state, age, message, workers, agent and conversation
- Banners from `SessionNews` and `WorktreeNews`; protocol version 5
- Hook files for every catalogue agent, through `install-agent-hooks` and `remove-agent-hooks`
- `multishell agent-hook`, always exiting 0; the retired `claude-hook` is silent
- The `--pid` ancestry walk
- `board list`, `ui show` and `hide`, `debug report` and `debug notifications` in the helper
- Tabs launch an agent from the catalogue or a custom command, found on the host's login PATH
- Agents resume by conversation id
- `tabs close`, `panes close` and `quit` refuse a busy agent without `--force`
- The Agents Dashboard and its sidebar row
- Tab and pane-row marks with the worker chip
- Notifications and the Dock badge
- Auto Rename and `worktrees auto-rename`
- All of the agent features on local and remote worktrees
- Daemon modules `sessions/agent_states/`, `state_wakes`, `worktree_states`, `agent_hooks/`
- Daemon modules `agent_detection`, `agent_requests`, `auto_rename/`, `bounded_run`, `login_environment/`
- Daemon module `git/rename_material`
- App modules `agents/`, `notifications/`, `agent_launch/`, `worktrees/auto_rename`
- App modules `sidebar/agents_row`, `pane_row` and `window_requests/board_requests`
- The `knob_toggle` component
- Helper modules `agent_hooks`, `commands/board` and `commands/ui`
- Core files `agents*`, `shared/agents*`, `shared/hooks*`, `integrations*` and `resources/opencode`
- Core files `model/workspace/agent_settings`, `store/agent_sessions` and `shared/json/key_order`
- Core's `sessions*` deleted
- A window's notifications start from its active state
- Fixed: A report line too long for the socket kept its `out` list and lost the report
- Fixed: A question asked through a permission message posted the permission banner
- Fixed: Split panes were numbered in tree order, not Swift's reading order, on sidebar rows and board cards
- Fixed: Board cards drew lines taller than Swift's, at GPUI's 1.618; now SF's 1.2 through `TEXT_LINE_HEIGHT`
- Fixed: A card's long branch was cut mid-letter where Swift gave `…/leaf`; cards now use `branch_name_form`
- Fixed: The hook-printing CLI test gave its two runs different data folders, which failed on Linux
- Fixed: The app's GPUI tests had no `TestAppContext` on Linux
- Fixed: A worktree's own Done never cleared; the app now tells each host the looked-at worktree
- Fixed: A `reportPaneState` request or a wire `Report` skipped the report's bounds
- Fixed: A resumable id such as `--dangerously-…` reached a relaunch
- Fixed: Hook files sorted keys by bytes where Swift sorted them case-blind and by number
- Fixed: Board cards kept stale git counts
- Fixed: A removed worktree's state and Auto Rename failure came back with a worktree made at the same path
- Fixed: A refused or cancelled removal stopped the worktree's Auto Rename
- Fixed: A worktree removed outside the app left its Auto Rename running
- Fixed: Dismissing a failed post-create hook never opened the held-back first tab
- Fixed: A card or banner left a collapsed project collapsed
- Fixed: A pid of 0 or below read as alive for good
- Fixed: A directory with `..` marked the worktree it climbed out of
- Fixed: A helper path holding `"`, `$` or `\` broke the hook line
- Fixed: Auto Rename spawned its agent after a stop that came during the git reads
- Fixed: A reconnected host was never told the shown worktree again, so a Done landing there stayed
- Fixed: Worktree states that came before their listener registered were lost
- Fixed: A narrowed watch order left the dropped worktrees' states standing
- Fixed: A directory report before the app's first watch order was dropped; up to 64 are now kept
- Fixed: Auto Rename's reader blocked for good on a child left holding the agent's output
- Fixed: Auto Rename kept the agent's whole output; it now keeps 1 MiB and stops reading 250 ms after exit
- Fixed: A long commit subject could take the prompt past Linux's 128 KiB argument; subjects stop at 300 bytes
- Fixed: A SessionChanged heard after a later one in its batch read the later summary, misplacing a runtime
- Fixed: The hidden board's clock kept waking it
- Fixed: A pane row with a chip and no state cut its title 7 px early
- Fixed: The `ui` and `debug` refusals listed fewer words than Swift's
- Fixed: Step 6's stop-while-the-index-settles test failed one run in eight on Linux, near a second's end

</details>

<details>
<summary>0c488d20 Remove unsafe and panicking calls, and fix the pty open's -6 flake</summary>

- `clippy.toml` lets tests `unwrap`, `expect` and `panic!`
- Workspace lints deny `unsafe_code`, `unwrap_used`, `expect_used`, `panic`, `unreachable`, `todo` and `unimplemented`
- `tests/` crates and `multishell-test-support` allow `unwrap`, `expect` and `panic!` at the crate root
- No `unsafe`, `expect`, `panic!` or `unreachable!` is left outside tests, with no allowed exception
- Programs start through `tokio::process` in place of our own `posix_spawn`
- `pty-process` gives a session's program its own session with the pty as controlling terminal
- `process-wrap`'s `ProcessSession` gives every other program a session of its own
- A child gets std's reset of the signal mask and SIGPIPE, where our spawn reset every signal
- tokio awaits each child's exit, in place of our kqueue and pidfd waits
- Sockets, polls, locks, signals and termios go through rustix
- The macOS process table comes from `sysinfo`, and local time from `jiff`
- The relay catches its signals through `signal-hook`
- Panics became let-else, types that hold only good values, and propagated errors
- The parked process and highlight crates and unused Core files moved out of the workspace into `.build/wip` and `.build/reference`
- Fixed: A macOS session launch failed `Unknown error: -6`; the pty's open is retried up to five times on it
- Fixed: A session test raced output into the attach's snapshot

</details>

<details>
<summary>bca69037 Rewrite PROGRESS.md as each commit's additions, changes and fixes</summary>

- Prettier leaves PROGRESS.md unwrapped so an item stays on one line

</details>

<details>
<summary>73f2f4de Bring PORT.md up to date for agents resuming the port</summary>

- Docs only

</details>

<details>
<summary>4413faf3 Fix the leftovers of steps 1 to 10 in terminals, the UI and the daemon</summary>

- Cursor blink at Ghostty's 600 ms, relit by output and focus
- IME and dead keys through GPUI's input handler, with the composing text underlined
- Mouse reporting to programs through libghostty's encoder, with Shift taking selection back
- Autoscroll while a selection drag passes the pane's edge
- The `clear_screen`, `reset`, font size and `jump_to_prompt` keybinds, with `ClearScreen` and `ResetScreen` requests
- The Ghostty config reread when the app becomes active, as Swift did
- A tooltip component, on tabs, dots, badges, rows, the worker chip and Show all terminals
- Accessibility roles and labels on tabs, rows, the knob toggle and the worker chip
- The New Tab menu, the tab context menu and the worktree menu, in Swift's order
- Inline worktree rename, user-installed themes and a saved sidebar width
- Word-wise caret moves, and Tab between a sheet's text fields
- A pulsing Waiting ring, and Reduce Motion on macOS
- The project icon's tint and the row's state slot
- A failed Auto Rename's reason behind a warning triangle on the row
- Clear Status on a worktree, with the daemon's `ClearWorktreeState`
- A guard against removing a worktree whose submodule has commits on no remote
- Window replies over 16 MiB go in parts
- Counts group by the user's locale
- A failed stage draws Swift's warning triangle, not a red square
- A Mac trackpad scrolls at Ghostty's doubled speed
- A connection that stops reading lets go of its session for others
- Unused hosts are let go of once nothing names them
- Git reads on the watch's task go through a blocking thread
- A worktree at a folder that is not UTF-8 is left out of the sidebar
- Fixed: A new host daemon numbered sessions from 1 again, so a pane could attach to another's shell
- Fixed: Git events sent between a reconnect and its first listener were lost
- Fixed: Two installs of one build at once shared one `.partial` file
- Fixed: A remote add refused for another host or a dropped connection alerted "not a repository"
- Fixed: A tab closed while its host was away left its shell running there
- Fixed: A failed remote open left the pane blank with no retry
- Fixed: A helper path holding `$`, a backtick, `"` or `\` broke the init scripts and fish's hook line
- Fixed: A negative OSC 133;D code read as Failed where Swift read no code
- Fixed: A hook payload nested past 128 levels reported nothing
- Fixed: A daemon dropped mid drain sent SIGHUP to an already reaped pid
- Fixed: A failing wait on a child recorded exit -1 and left the child running
- Fixed: Closing a session whose exit waited on a full channel hung the client
- Fixed: The "session went quiet" test flake, from output landing in the attach's snapshot
- Fixed: A return to the front kept git's ignore answers
- Fixed: A cancel arriving between operations was lost and the next one ran
- Fixed: A worktree under removal dropped its port block once git forgot its record
- Fixed: A context menu's dismiss closed the menu a right click on another row had just opened
- Fixed: Wheel scroll on the alternate screen sent arrows to a program tracking the mouse
- Fixed: `scroll_page_fractional` rounded where Ghostty truncates
- Fixed: The middle-click paste read the clipboard, not Linux's primary selection
- Fixed: A name landing while the rename field was open replaced what was being typed
- Fixed: `ClearWorktreeState` could not carry a path that is not UTF-8
- Fixed: A listed worktree at a folder that is not UTF-8 made every state save fail

</details>

<details>
<summary>7e3864b6 Finish the leftovers of steps 5 to 10 in sheets, the sidebar and hosts</summary>

- The New Worktree sheet's Based-on picker, new or existing branch choice, agent toggle and task field
- Linked and copied files for a new worktree, from the project's settings
- The sidebar's Hidden section, the worktree sort menu and the projects filter, which sets case and accents aside
- Swift's project removal prompt, naming live terminals, hooks and worktrees
- Git found on the host's login-shell `PATH`, past Apple's shim through `xcrun`, and run with its variables
- A host removes builds no app has used for 30 days, never its own or one whose daemon answers
- Reduce Motion from the settings portal and the taskbar badge over D-Bus on Linux
- Bundled glyphs for 25 of Swift's project icon names
- Segmented control and pop-up button components
- zsh reports go through the helper on Linux, as bash and fish do
- Debug builds keep their own panel widths, and tests read only scratch folders
- `split_keys` is gone in favour of `tab_area::shortcuts`
- Fixed: Clicking into the rename field of an unselected worktree committed the rename
- Fixed: The mouse's back and forward buttons were never registered
- Fixed: Rereading the settings undid the mouse reporting toggle
- Fixed: A pane hidden mid-drag never saw the button's release
- Fixed: Two keybind and text-field tests did not reach the paths their names claimed

</details>

<details>
<summary>bfc56a2b Fix the bugs a review of every crate found, and trim its comments</summary>

- The New Worktree sheet's project picker, telling same-named projects apart by folder
- Help for `panes`, and the missing tabs and worktrees forms in the helper's help
- The badge and selection clipboard moved into `platform/`
- Comments over two lines are cut to two across every crate
- Terminal output skips summaries when no screen event changed, and the last subscriber takes the chunk without a copy
- Fixed: Shells never reported the agent typed at their prompt, as the scripts' agent list was empty
- Fixed: Typing a space in the New Worktree name replaced everything typed before it
- Fixed: Clicking a text field without the keyboard left keys going to the other field
- Fixed: A worktree list answered late could drop a worktree just made, with its tabs
- Fixed: Two connections opening one pane at once each started a shell
- Fixed: A second app attached to a session never saw it exit when another app closed it
- Fixed: A huge cell width from the wire panicked the sessions thread in debug builds
- Fixed: `worktrees remove --delete-branch` judged the trunk from the setting, not the branch git resolved
- Fixed: The Last commit sorts fell back to name order
- Fixed: Rows shown by the filter, the Hidden section or the board kept stale git badges
- Fixed: Pane rows followed the order tabs were opened, not the strips
- Fixed: The worktree menu's new tabs stayed under the board or a creation view
- Fixed: Clicking the selected row left the keyboard in the filter or rename field
- Fixed: The board showed cards for saved panes whose shells had never started
- Fixed: `panes split` from a pane the app did not hold was refused; it splits the tab in view
- Fixed: A branch sharing its name with a tag did not block a new one
- Fixed: A staged rename's count depended on how its old name was spelled
- Fixed: The Linux ssh test host's config broke on a folder holding a space
- Fixed: Null worktree flags in the state file dropped the worktree
- Fixed: The window, projects and config usage errors were worded unlike Swift's

</details>

<details>
<summary>efea151e Fix a flaky git test, a lost withdrawal and blocking reads in the daemon</summary>

- `RequestFailure::Unanswerable` answers a later request no handler claims
- Path checks, removal checks and the folder watcher's arming run off the async runtime's threads
- An old build's socket is probed without blocking, through `helper_socket::is_listening`
- The New Worktree sheet's branches come from one `for-each-ref`
- `debug screenshot --settings` says it is not in this build yet
- Fixed: A git-watch test flaked when git's automatic maintenance pruned its half-made worktree folder
- Fixed: A window request's withdrawal could reach the app before the request and be lost
- Fixed: A daemon start hung on Linux probing an old build's daemon with a full backlog
- Fixed: The removal prompt counted a new folder of untracked files as one change
- Fixed: A share below the minimum rounded its points where Swift truncated them

</details>

<details>
<summary>f3901fd1 Grow the task field to eight lines, and fix stale panes, glyphs and sheets</summary>

- Text fields' multi-line mode, 3 to 8 lines then scrolling, with Option+Return for a line break
- An icon slot in pop-ups and menus, and each project's icon in the New Worktree picker
- Screen-reader labels on the new remote project button and the Agents Dashboard row
- One-line fields clip to their box and scroll to keep the caret in view
- Sheets follow the system's light or dark, through `sheet_theme`
- `worktree_tabs` groups tabs in one pass: 11.2 to 1.0 ms at 100 worktrees of 5 tabs
- A row measures its badges at most five times a frame, not six
- `requested_agent`, the chevron and state dot, the sidebar's field colours and the row width are each one shared helper
- A pasted CRLF becomes one space in a one-line field
- Fixed: A project dropped over its worktree rows did not move
- Fixed: Pane bounds were read from another worktree's panes after a switch
- Fixed: A report's `startedAt` drifted by the age of the summary it read
- Fixed: A worktree recreated in the same folder showed the old git counts
- Fixed: A glyph after a combining mark drew a cell off
- Fixed: Ghostty's `font-feature` lines were ignored, and a comma list was refused whole
- Fixed: The New Worktree sheet's agent toggle drew a grey pill with no knob

</details>

<details>
<summary>6346efed Show each worktree's files, changes and search in a side panel (step 11)</summary>

- The Files panel beside the tab area, its width saved as `filesPanelWidth`, 250 pt up to half the room
- The Files page: a tree from git's files and untracked ones, with marks, folder dots and change letters
- The Changes page, grouped as Swift groups them, with the Modified or Branch scope
- The Search page: git grep with case, word and regex toggles, a paths field, a 150 ms debounce and Up and Down stepping
- Daemon protocol 8: `ListFiles`, `ReadFolder` and `SearchText`, stopped by `StopOperation`
- View menu items with Cmd+Shift+F, C and S, Ctrl+Alt on Linux
- The helper's `files list`, `filter`, `expand`, `collapse` and `search`, and `ui menu PATH`
- The `glyph_button`, `glyph_tabs`, `field_well`, `panel_footer` and `disclosure_chevron` components
- Only the worktree in view keeps its file listing, as a Linux-sized one holds about 80 MB
- Fixed: A helper search answered from whichever worktree came into view before it landed

</details>

<details>
<summary>0fcaf01c Open files, diffs, images and all changes in tabs (step 12)</summary>

- The `multishell-highlight` crate back in the workspace, colouring text tabs
- Daemon protocol 9: `OpenFile` and `ReadFile`, with `FilesChanged` re-reading an open tab
- Text tabs with line numbers, and diff tabs unified or split with word changes
- Find in a tab, Cmd+F, G and Shift+G, Ctrl+F, G and Shift+G on Linux, taking a panel search's text
- Image tabs with Before and After, capped at 3,072 pixels
- The All changes tab, opened from a Changes row at that file
- The Files panel's row menu, a fitted width on a double click, submodule rows and a search spinner
- The Files panel lights the row of the file in view
- Text decodes as UTF-8, else Windows-1252
- Markdown and SVG open as source until rendered tabs land

</details>

<details>
<summary>2a974a8b Jump to any worktree, tab, file or command from a quick switcher (step 15)</summary>

- Cmd+P and Shift+Cmd+P, Ctrl+Shift+P and Ctrl+Alt+Shift+P on Linux, in the View menu
- Scopes All, Agents, Worktrees, Tabs, Files and Commands, stepped by Tab
- Matching letter by letter with case and accents set aside, ranked as Swift ranked it, waiting agents lifted
- Recent worktrees when the field is empty, and changed files on Files
- Commands from the menu bar's enabled items with their keys
- `ui switcher` and `ui dismiss` from the helper
- Fixed: Titles that fitted were still cut short
- Fixed: The switcher listed its own two menu items under Commands

</details>

<details>
<summary>2906780e Edit app and project settings in a Settings window (step 16)</summary>

- The Settings window, Cmd+, or Ctrl+, and Project Settings… from a project's menu
- App pages: General, Worktrees, Terminal, Agents with Auto Rename's agent, model and effort, Notifications, Appearance, Shortcuts
- Project pages: General with the sort override and icon palette, Worktrees, Hooks, Terminal, Agents, Integrations
- Shortcut recording with taken and reserved keys, the reset arrow and Restore Defaults
- A slider component and a scrolling context menu
- `ui show settings|project-settings --page` and `debug screenshot --settings`
- Fixed: Opening Shortcuts aborted the app, as Restore Defaults read the view while it drew
- Fixed: Text fields drew their text selected while unfocused
- Fixed: A blank branch prefix still showed its example caption

</details>

<details>
<summary>b68a1cf5 Merge the quick switcher (step 15) onto file tabs</summary>

- A switcher's file row opens the file in a tab

</details>

<details>
<summary>d151c4db Merge the Settings window (step 16) onto the quick switcher</summary>

- The catalogue keeps one copy of the switcher's two menu titles, which both branches added

</details>

<details>
<summary>de77a30b Select and copy text in file and diff tabs (12i)</summary>

- Drag, Shift-click, double-click for a word and triple-click for a line, a held drag scrolling every 15 ms
- Cmd+A and Cmd+C, Ctrl+A and Ctrl+C off macOS
- A unified copy across removed and added rows as `git diff` prints them, else plain text with tabs and cut lines whole
- Find's chosen match as the selection; the PRIMARY selection on Linux
- Fixed: A click on the find bar also pressed the rows under it

</details>

<details>
<summary>630f7a28 Keep a file tab's scroll across hiding, relaunch and Split (12i)</summary>

- A file tab's top line kept across hiding, relaunch, Unified and Split, and a font size change, saved in Swift's keys at quit
- Fixed: A sideways scroll past the widest line stayed until the next wheel event

</details>

<details>
<summary>1fa7fd9c List the Swift features the port still lacks in TODO.md</summary>

- An audit against the Swift app reopened steps 2, 3, 5, 6, 10, 11 and 16 and split 13 to 21 again by feature

</details>

<details>
<summary>a0e6e2b5 Merge the shown file in listings and the All changes button (12k)</summary>

- The Changes page's All changes button beside its filter
- Fixed: The helper's files listings said no row was shown

</details>

<details>
<summary>49f0cb49 Merge the helper's open-file and open-all-changes (12l)</summary>

- `tabs open-file` and `tabs open-all-changes`, in Swift's requests and refusals

</details>

<details>
<summary>61c34857 Merge All changes' near-screen reads and sticky header (12j)</summary>

- The top file's header held over its rows until the next pushes it up
- A file is read once the list lays it out, not all at once
- Fixed: A commit emptied the tab, as a re-listed file dropped its rows to Reading
- Fixed: A pushed header snapped back when the list was built again

</details>

<details>
<summary>0bd51e00 Merge the shortcut counts and (i) popovers (16k)</summary>

- Changed-shortcut counts on the Shortcuts parts' sidebar rows
- (i) help in a popover on a press, and a popover component

</details>

<details>
<summary>5075263d Merge the Actions page's Keys column (16i)</summary>

- The Actions page's Keys column: record, clear, and refuse keys a menu command holds
- Fixed: Renaming an action on each keystroke moved another action's keys and kept blank or repeated names

</details>

<details>
<summary>dc9861c5 Merge .multishell.json reading and confinement in Core (16j)</summary>

- Core reads `.multishell.json` in Swift's keys and confines its directory and lists to the checkout
- `sha256_hex` and the listed-path check moved from the daemon to Core

</details>

<details>
<summary>c79eee85 Merge the agent hooks rows in Settings (16h)</summary>

- Daemon protocol 10: `ReadAgentHooks` and `ChangeAgentHooks`
- A row per agent on the Agents page with Add, Update and Remove, and Swift's refusal alert

</details>

<details>
<summary>d34634b4 Flatten PROGRESS.md and record the merged slices in PORT and TODO</summary>

- Docs only

</details>

<details>
<summary>8dcc615a Scroll each All changes file sideways on its own (12j)</summary>

- Each file scrolls sideways on its own, the axis kept for a whole gesture
- Fixed: Landing a 50,000-file list took 2 s on the main thread, as the read queue scanned its order

</details>

<details>
<summary>2c9c52f5 Find in the All changes tab, and keep its top file on a re-list (12j)</summary>

- Find over the rows shown, in Split the file on disk's side, with the file tab's bar and keys
- Fixed: A re-list putting a file above the top one jumped the list to the wrong file

</details>

<details>
<summary>25cc75d5 Select and copy text in the All changes tab (12j)</summary>

- Selection and copy within one file and column, find's match selected
- Select All takes the file selected in, else the file at the top

</details>

<details>
<summary>a5fa5366 Light the top file's Changes row and box the stepped change in All changes (12j)</summary>

- The Files panel lights the Changes row of the file at the tab's top
- A step boxes every row of its change
- Switching Unified and Split keeps the top, the selection and find's match on their source line
- Fixed: A file above the step being read moved its box onto another change

</details>

<details>
<summary>cd4c26c5 Say where the unfinished slices and a hung daemon test are in PORT.md</summary>

- Docs only

</details>

<details>
<summary>2ae9153a Add the All changes bar menu and a failed Branch read's message (12j)</summary>

- The bar's menu with Swift's items, and a failed Branch read's message
- Fixed: A daemon git-watch test could hang, its runtime waiting on a blocked read of a FIFO

</details>

<details>
<summary>ff1cd7e7 Drop the hung-test note from PORT.md now 12j is committed</summary>

- Docs only

</details>

<details>
<summary>bbde2698 Add the helper's tabs step, and answer switcher --choose once a file opens (12l)</summary>

- `tabs step`, in Swift's request and refusals, asked again while the tab is read
- Fixed: `ui switcher --choose` on a file row answered done before the file opened, and could open a PDF in its app

</details>

<details>
<summary>42bd6c0b Add the helper's tabs find, and lengthen a file tab's title as Swift did (12l)</summary>

- `tabs find` opens, steps and closes a tab's find bar, in Swift's request and refusals
- A file tab's title gains its folder when another open file in the worktree shares its name
- Fixed: Closing find over a hidden tab pulled the keyboard to it

</details>

<details>
<summary>c29058e0 Run the Linux checks in Apple's container instead of Podman</summary>

- Linux checks run in Apple's `container`, each in its own 8 GB VM, with a named DNS server

</details>

<details>
<summary>66dfdd3c Install the command line tool from Settings, and read its state from its link (16h)</summary>

- Install CLI… on the Agents page, through osascript on macOS and pkexec on Linux, off the main thread
- The tool's state read from /usr/local/bin/multishell when the page opens, not on each redraw

</details>

<details>
<summary>ce4cbf6c Show each agent's hooks file as written, in a popover with Copy (16h)</summary>

- Show on each agent's row: the file as an install writes it, in a popover with Copy
- Daemon protocol 11: the hooks rows carry what an install would write
- Fixed: The alerts for a file Multishell won't rewrite had lost Swift's pointer to Show

</details>

<details>
<summary>a0a17632 Reorder actions in Settings by dragging their handle (16i)</summary>

- Actions reorder by dragging a row's handle, an accent line on the rule where it will land
- The sidebar's half-of-row test and insertion line shared as a component

</details>

<details>
<summary>d972a2fc List the installed editors in Settings from Swift's catalogue (16i)</summary>

- General's editor pop-up lists the installed editors from Swift's catalogue of 21
- Daemon protocol 12: `FindEditors` finds editor commands on the login shell's PATH
- On macOS the app asks Launch Services for each editor's bundle id

</details>

<details>
<summary>e20ff6ae Collapse each TODO.md step and PROGRESS.md commit until opened</summary>

- Docs only

</details>

<details>
<summary>2456e117 Keep TODO.md's unfinished steps open, collapsing only those all done</summary>

- Docs only

</details>

<details>
<summary>bfe3e950 Stop Settings crashing as the pointer enters a Same button</summary>

- Fixed: Settings crashed as the pointer entered a Same button

</details>

<details>
<summary>5c8bfc86 Give no program the launching shell's mise and direnv state (3k)</summary>

- Fixed: Hooks, git and the login capture were given the launching pane's port and socket, and mise's and direnv's record of its session
- `multishell-test-support` can run a test again in its own process with variables set

</details>

<details>
<summary>c7625b42 Reveal a file tab's file and copy its path from its menu (12i)</summary>

- Reveal in Finder and Copy Path in a file tab's menu, the same items a Files panel row has
- Every reveal goes through one function, which only records the path in tests

</details>

<details>
<summary>3e5a1547 List in TODO.md what the Swift app does that no step named</summary>

- Docs only

</details>

<details>
<summary>850f0001 Record the crash fix and first agent slices, and where the rest is</summary>

- Docs only

</details>

<details>
<summary>0ece4811 Open the Changes page from a row's line counts (11f)</summary>

- A click on a row's line counts selects the worktree and opens Changes under Modified, its filter cleared
- Fixed: The app froze when that click cleared the filter of a worktree not in view
- Fixed: The header showed the panel's toggle while a create or removal stood in for the tabs, where it did nothing

</details>

<details>
<summary>414ea11e Reopen the window where it was left, at least 720 by 420 (2f)</summary>

- The window reopens where it was left, on the same screen, from `window-frame.json` beside the state file
- A least window size of 720 by 420, which `window size` keeps to as well as to the screen
- The helper's `window full-screen`, `sidebar-width` and `panel-width`
- Fixed: The sidebar could take half the window beside an open Files panel

</details>

<details>
<summary>2a9da781 Record the window frame and line count slices in PROGRESS.md</summary>

- Docs only

</details>

<details>
<summary>728fa6be Run this build's multishell when typed in a pane (3k)</summary>

- Panes are told their tab and the process their shell is a child of, in `MULTISHELL_TAB_ID` and `MULTISHELL_APP_PID`
- Fixed: `multishell` typed in a pane ran another build or was not found; the app's own now leads PATH, on a remote host that host's
- Fixed: A report typed at a pane's prompt named the app's own process

</details>

<details>
<summary>27b090fb Ask before trusting a repository's .multishell.json (16j)</summary>

- A sheet asks whether to trust what a repository's `.multishell.json` runs or names on disk, when its project is turned to; nothing in the file is applied yet
- The answer is kept per version of the file, so any edit asks again, and a question goes as its file changes
- Daemon protocol 13: `SharedSettings` carries the file, read and confined on the project's host

</details>

<details>
<summary>8043ad44 Open the typed search's line on Return, not the last one's (11h)</summary>

- Fixed: Return in the Search field opened a line the text before had found, or one a rerun no longer listed
- Fixed: A searched file opening in a worktree not in view took the keyboard into its hidden find bar

</details>

<details>
<summary>17c1ed40 Draw panes in the font and size chosen in Settings (3o)</summary>

- Panes draw in the terminal font and size from Settings, open ones resizing their sessions as either changes
- A font picked in Settings replaces the Ghostty file's list; the reset key returns to the size in Settings

</details>

<details>
<summary>46d901f4 Give a file tab's bar its file's menu and a narrow one's (12i)</summary>

- A file tab's bar ends in its file's menu, and a narrow one moves its switches to a View Options menu
- A screen reader can press New Tab
- Fixed: Pressing a menu's button a second time reopened the menu, in the All changes bar, the sort button, Settings and the New Worktree sheet

</details>

<details>
<summary>945a4243 List, show and rename tabs and clear dots by command (2g, 6f)</summary>

- `tabs list`, `show`, `rename` and `clear-status`, `panes clear-status` and `worktrees clear-status`
- `help environment` lists what a pane's shell is given, and `tabs resize` prints the tab as `tabs show` does
- A file or All changes tab is refused by name where a terminal's is needed
- Fixed: A split tab's dot followed only its focused pane; it shows the most urgent, and a click clears them all
- Fixed: `isLive` was true for a pane whose shell had not started
- Fixed: `debug report` gave a pane's shortened title, not the program's own

</details>

<details>
<summary>ef17cb1d Offer each agent in a worktree with no tabs (10g, 11i)</summary>

- A worktree with no tabs names itself and has a button for a shell and for each agent its host has
- A failed search's words can be selected and copied
- Resting on the footer of the Files, Changes or Search page shows all of it
- Fixed: The header named the worktree selected before while another was being created
- Fixed: Windows did not redraw when a host answered with its agents

</details>

<details>
<summary>1a1f28c6 Open a worktree in the chosen editor from its menu (17f)</summary>

- Open in Editor on a local worktree's menu hands its folder to the chosen application, or to that editor's own command run through the project's shell
- An alert says when no editor is chosen, it is not installed, or it failed
- Daemon protocol 14: `RunEditor` runs an editor's command and answers as it ends

</details>

<details>
<summary>496bfa32 Fit the sidebar to its widest row on a double click (2i)</summary>

- A double click on the sidebar's edge fits it to its widest row, scrolled into view or not
- The Files panel's fit is rounded up to a whole point, as the sidebar's is

</details>

<details>
<summary>9d567ca7 Open web and mail links in a pane with Cmd-click (3g)</summary>

- With Cmd held, or Ctrl on Linux, the link under the pointer in a pane is underlined and the pointer is a hand
- Cmd-click opens web and mail links that pass Swift's rule; a link an OSC 8 sequence names is shown and opens nothing yet
- A link wrapped over several rows is one link, also half scrolled out of view

</details>

<details>
<summary>e530d548 Use a trusted .multishell.json wherever a setting acts (16j)</summary>

- A repository's file fills the gaps the user left; what can run or reach the disk waits for the yes
- A create and a removal read the file again on its host at each use, so one edited after a yes runs nothing
- The repository's file lists reach a create, and an entry leading out of the checkout fails the list
- The icon, sort order, default branch and first tabs take the file's values in the sidebar, header, switcher and sheet
- Fixed: removing a project while its worktree was being removed skipped the pre-delete hook
- Daemon protocol 15: `ReadSharedSettings`, and `FilePlacing` says whose list it is
- `make test TESTS="name"` runs only the tests whose names contain it

</details>

<details>
<summary>59a5ada9 Play the notification sound with a banner on macOS (10h)</summary>

- In an app bundle on macOS a banner plays the system's notification sound, in front or behind
- The first banner waits for the permission dialog, and only each pane's latest is posted after it
- New dependency: `mac-usernotifications`, as GPUI's banners are silent

</details>

<details>
<summary>ff90e99c Open a worktree in a terminal editor or a custom command (17f)</summary>

- Neovim, Vim, Emacs and Helix open in a tab titled with their name, its worktree brought into view
- The custom command runs in a tab as typed, its path read from a variable; a line without `{path}` is given it
- An empty custom command says where to type one
- Open in Editor is greyed only while the worktree is busy

</details>

<details>
<summary>a743f565 Follow the title bar's double click on every header band (2h)</summary>

- A double click on a header band zooms, minimizes or does nothing, as the desktop's setting says
- Buttons on a band and a panel's edge keep their double click
- Linux follows GNOME's setting, and maximizes where the desktop does not offer it

</details>

<details>
<summary>2109613a Close and move a file or All changes tab from the keyboard (2j)</summary>

- Fixed: Close Pane, Close Tab and Move Tab to New Group did nothing on a file or All changes tab

</details>

<details>
<summary>34a2b8c2 Title Auto Rename's failure banner and fit sheets to the window (10i)</summary>

- Auto Rename's failure banner says so first, and goes once the failure is cleared or a new run starts
- Fixed: the New Worktree and remote project sheets' buttons were cut off in a short window; their rows scroll now
- Fixed: the trust question's buttons were cut off there too; its text box shrinks and still says when there is more below

</details>

<details>
<summary>2aa867b7 Track the trunk, guard Remove Worktree and read failed hooks (6g, 6i, 6k, 6l, 6n, 2k)</summary>

- A branch started at the trunk's remote copy is left to git's tracking config; any other start tracks nothing
- Remove Worktree is greyed while its worktree is being made, removed or checked out, and after a failed stage until Dismiss
- An add that died is listed again each minute until git's lock is old enough to call it finished
- Force Deletion is offered again where the branch moved since the refusal
- A failed hook's output can be selected and copied, and Cancel's tooltip says what it ends
- Fixed: hiding a project's first worktree opened the Hidden section
- A file tab's tooltip gives its path

</details>

<details>
<summary>2d753ceb Focus, split marks and card menus, and hold counts mid-checkout (9d, 9e, 10j, 7e)</summary>

- A row keeps its last change counts while its tree is being written, and is read again once that ends or fails
- A click into a file or All changes tab, or a strip's empty part, focuses its group
- A split tab has its own symbol where no agent is at its prompt
- A board card has its own Clear Status
- Fixed: Tab could move to a sheet's field out of view, and scrolling a sheet left an open list behind

</details>

<details>
<summary>d5f655b3 Open files in the editor at a line, and find in file tabs (17f, 12i, 12m)</summary>

- Open in Editor takes a file from panel rows, tabs, the bar and the notices of files a tab cannot show, at a line where the editor takes one
- With no editor chosen a file opens in the system's text editor
- File and All changes tabs have a right-click Copy, and keys that scroll and select
- Cmd+F takes the selected text, and Shift+Return goes to the previous match
- Daemon protocol 16: `RunEditor` takes a line and column

</details>

<details>
<summary>4b563bb2 Show and export the repository's settings, and choose a shell (16j, 16m)</summary>

- Project pages say where a value comes from, with the trust card that changes an answer, and the Actions page lists the file's actions
- Export writes the settings in force over `.multishell.json`, keeping keys this build does not know
- `config project` `list`, `get` and `set`
- New panes start the shell the project or the settings chose
- Fixed: a create or a removal went on without a trusted hook where `.multishell.json` could not be read; it now stops and says why
- Daemon protocol 17: `WriteSharedSettings`

</details>

<details>
<summary>889286d5 Open file links in panes, and close a pane that cannot start (3g, 3p)</summary>

- Cmd+click on a path, a `file:` URL or an OSC 8 file link opens a text file in the chosen editor at its line, a folder, image, document or archive in its default app, and beeps for anything else
- The same over a program holding the mouse, bare file names included
- A text file on another host opens in a file tab
- A pane whose program cannot start closes, with one alert
- A saved tab whose start folder is missing starts in the daemon's own folder, and one whose chosen shell is no longer installed starts the login shell
- Fixed: a link was underlined under an open sheet
- Daemon protocol 18: `OpenLink`

</details>

<details>
<summary>47ce0ed2 Refuse a worktree whose folder is gone, and dash branch names as typed (6j, 6m)</summary>

- Selecting a worktree, or opening a tab, split or terminal editor in one, whose folder is missing or does not answer within a second says so in an alert
- The branch field turns an unusual character into a dash where it is typed, and leaves text being composed alone
- Daemon protocol 19: `HasFolder`

</details>

<details>
<summary>2d504c0b Open a search line at its match, and keep the stepped change (12n, 12o, 12p, 12q)</summary>

- A search line opens its file with that very match selected, for a regular expression too
- The stepped change keeps its box across a re-read and a hide, and loses it to a click elsewhere; the arrows count from what is in view
- All changes offers Show Branch on an empty Modified tab, and Open File beside an image's or a capped file's notice
- A tab's change dot covers images and binary, too large, unreadable and empty files
- Daemon protocol 20: `FileRead` carries the file's change

</details>

<details>
<summary>f87ba13d Projects, the sidebar and every setting from the helper (5h, 5i, 5j, 5k)</summary>

- The helper's `projects` `remove`, `move`, `expand`, `collapse`, `expand-hidden`, `collapse-hidden` and `refresh`, `sidebar list` and `ui filter`
- `config global` `list`, `get` and `set` for every key the Settings pages write
- A project git cannot read is dimmed with one alert, and listed again each minute until it can be read
- Removing a project stops its running creates and hooks
- Daemon protocol 21, for the new window requests

</details>

<details>
<summary>bbfafcdf Each host asked for its tools, and notification permission (16k)</summary>

- Turning a notification on asks for the permission; the page says where to lift a refusal
- Integrations say whether `gh` and `circleci` are installed, new enough and logged in on the project's host
- Shells are searched for on the host's login PATH, and a missing login shell is said
- A Global value links to the page that sets it; a default branch none was found for is said; worktrees without ports are named
- Font lists put monospaced families first, mark a missing one and can refresh; the icon palette takes the arrows and Return
- Recording a shortcut shows the held modifiers and ends on a click elsewhere
- Removing a project leaves Settings open on All Projects, and Settings opens on the workspace window's screen
- Daemon protocol 22, for the two new questions to a host

</details>

<details>
<summary>804dbf5a Find in a terminal's scrollback (3h, part of 3l)</summary>

- A find bar per pane over the engine's own search: matches lit in view, a count, next and previous, Cmd+F over a selection, and keys of their own off macOS.
- `panes find` and `panes show`, the first answered once the scrollback has been read.
- The find bar, its actions and its field are one module for file tabs, All changes and panes.

</details>

<details>
<summary>9b8fa5b5 Fetch, and updating from the base on the host (6h, 20a, part of 20b)</summary>

- A hook starts through the project's Shell setting, or the login shell once that shell is gone.
- A project's Fetch in its menu and `projects fetch`, with a spinner on its row; it ends once worktrees and merges are read again.
- The daemon's half of Merge from Base and Rebase onto Base: every refusal checked against git, the base's remote fetched, and a conflict left in progress for someone to resolve. No menu asks for it yet.
- The tests of an agent's first command run in each shell again. They had all run in `/bin/sh` since a shell could be chosen.

</details>

<details>
<summary>eb2134db Questions before a quit, a close or an unsafe paste (5g, 17a, 17b)</summary>

- Cmd+Q and the window's close button ask while a shell on this machine is live, and say how many hold a working agent; `multishell quit` still asks nothing.
- Closing a pane or tab whose agent is working asks first.
- A paste Ghostty's rule calls unsafe shows its text in a sheet, with Paste on Return; the sheet goes if its pane ends.
- A placeholder where no worktree is selected, with New Project where there is no project; the project menu's Refresh and Reveal.
- One module for alerts, in place of a copy of the OK prompt at each caller.

</details>

<details>
<summary>40fba35d Scroll bars, a hidden tab's file, and review comments kept (12r, 12s, 12t, 12u, 13a)</summary>

- A thumb over the edge of the Files, Changes and Search lists, file tabs and All changes, hiding a second after a scroll unless the system keeps them shown.
- A tab behind another is struck through once its file goes, and not once it is back.
- A click on a file, or a switcher row, that opens nothing beeps.
- A commit in a repository embedded in a worktree reads its open files again.
- Review comments are read from and written to the files the Swift app kept, byte for byte; one that will not read is set aside with an alert. Nothing writes a comment yet.

</details>

<details>
<summary>76e93258 The helper types, pastes, presses, reads and waits in a pane (3l)</summary>

- `panes type`, `paste` and `key` reach a pane's program as a person's typing would, the keyboard staying where it was.
- `panes read` prints a pane's screen or scrollback, and `panes wait` returns once its state or a line of its text is the one asked for.
- A paste from the helper is never asked about, as no request waits on a dialog.

</details>

<details>
<summary>46103c7d Merge from Base and Rebase onto Base, from a worktree's menu (20b)</summary>

- A worktree's menu merges its base in or rebases onto it, fetching the base first; its row spins and names the step.
- It asks first where an agent is working there or a rebase would rewrite a pushed branch, and says by name why it will not run.
- A worktree being updated cannot be removed.
- Refresh, from the menu or the helper, reads a project's default branch and merged badges again too.

</details>

<details>
<summary>989524ac User themes redrawn as they are saved, and the alerts for what fails (16l, part of 17d)</summary>

- A theme saved in the themes folder is drawn at once; Settings gains a button to reload it, and Open Folder writes the built-ins there as examples.
- A theme file that will not read is named in one alert until it is fixed.
- Alerts for a state file that will not read or save, git not found, no agent chosen, no port block left, too many open files, a repository with no commits and a link nothing opened.
- A second copy of the app says another is running, saves nothing and starts no shell.
- A removal refused says why in Swift's words and what to do next.
- The git watch no longer hears files being opened, which on Linux it did.

</details>

<details>
<summary>8efff4e1 Files dropped or copied onto a pane (part of 3i)</summary>

- Files dropped on a pane, or copied and pasted in it, go in as quoted paths, or as mentions where an agent holds the prompt; a name with a control character is left out.
- The pane under a drag of files is bordered, once its shell has started.
- The daemon tells the app where the agent at a prompt runs, which its mentions are relative to.

</details>

<details>
<summary>a6649736 A stopped merge or rebase, read and aborted on its host (part of 20c)</summary>

- A worktree's status names a merge or rebase stopped partway, whoever began it. Nothing draws it yet.
- The daemon aborts the one stop it is asked about, and leaves one that took its place.

</details>

<details>
<summary>081a8626 Review comments on lines of file and diff tabs (part of 13b, 17a)</summary>

- A press or drag on the gutter's +, or Comment on Lines… in the text menu, opens a composer under the lines. All changes has none of this yet.
- Comments show as cards under their lines, follow the text they quote as the file changes, and can be edited, deleted or dismissed.
- Closing a file tab with a comment half written asks first.

</details>

<details>
<summary>0caf4830 The full menu bar (part of 17c)</summary>

- The menu bar lists every command built so far, greyed while it cannot act and ticked where it is on. Undo, Redo, the Review pane, Actions, About and Enable Debug Tools wait on their steps.
- Tab and pane keys act on the tab in view wherever the keyboard is in the window, and do nothing under a sheet or the Agents Dashboard.
- New Worktree, New Project, New Shell Tab, New Agent Tab and Open in Editor have keys on both systems.
- The multishell ui menu command lists every item, and refuses a greyed one.

</details>

<details>
<summary>0641d63b A second launch brings the running copy forward (19f)</summary>

- A second launch brings the running copy's window forward and quits, where it opened beside it with an alert.
- The multishell open command starts the app or brings it forward.
- A command typed at the app itself goes to its helper.
- The app and the host daemon raise their open-file limit at launch.

</details>

<details>
<summary>f20f94ae Pasted images (3i)</summary>

- Pasting a copied image types the path of a file saved once per copy, or a mention of it where an agent holds the pane.
- Saved images are swept at launch once a week old.
- On Linux a copy pastes one image, and on Wayland any text beside it hides it.

</details>

<details>
<summary>8f0b45c7 An update stopped on conflicts, in the app (20c)</summary>

- A worktree whose merge or rebase stopped says so on its row with its conflicts counted, or shows a warning where the row is crowded.
- Abort Merge and Abort Rebase replace the two updates in that worktree's menu, asking first where an agent is working.
- An abort leaves another stop that took the first one's place, and says so.

</details>

<details>
<summary>3c3517c1 Undo and redo in text fields (17g)</summary>

- Each text field undoes and redoes its own edits, a word, a run of deletions or a paste at a time.
- Undo and Redo are in the Edit menu, greyed where the field with the keyboard has no step to take.
- `ui menu` greys Cut, Copy, Paste and Select All by the same rule, and refuses one that nothing would take.
- Typing in the middle of the Files filter no longer sends the caret to the end.

</details>

<details>
<summary>75f29103 Review comments in All changes (13b)</summary>

- Comments are written, shown and edited in the All changes tab as in a file tab, by the gutter's +, a drag or Comment on Lines.
- A comment keeps its lines and two either side out of a fold, and a draft is kept while its file is collapsed, unread or off the list.
- A + refused over an unsaved draft scrolls to that draft in either tab.
- A split's divider no longer breaks beside a card on the right.

</details>

<details>
<summary>178f614b Shortcut changes applied, and About (17c)</summary>

- A shortcut changed in Settings takes effect at once in menus, tooltips, key bindings, the quick switcher and `ui menu`.
- Settings on Linux shows Linux's keys, and refuses and warns by Linux's rules.
- On Linux Ctrl+Shift+G finds next and Ctrl+Shift+H finds previous in panes and file tabs alike, and a file tab no longer takes Ctrl+G.
- About names the version, the commit the build came from and the licence.

</details>

<details>
<summary>98289f80 `worktrees update` (20d)</summary>

- `worktrees update` merges or rebases a worktree from its base and prints how it ended, with the conflicted paths where it stopped.
- It refuses where the app would ask, and names the flag that goes past it: `--force` for a working agent, `--rewrite-pushed` for a pushed branch.
- `worktrees show` names a merge or rebase stopped there and the step of an update under way.

</details>

<details>
<summary>966703ad Programs' clipboard and colour queries (3j)</summary>

- A program's clipboard write lands, and its read is answered where the Ghostty file says `clipboard-read = allow` (OSC 52 and kitty's 5522).
- A program that asked to hear of pastes is told of one and reads the text itself.
- Programs that ask are told the theme's colours and whether it is light or dark, and hear it turn.
- The cursor is a lock at a password prompt. Secure keyboard entry on macOS is still open.

</details>

<details>
<summary>71cef597 The macOS app bundle (19a)</summary>

- `make app` and `make release` build Multishell.app, and `make install` puts the release one in `INSTALL_DIR`.
- A debug bundle has its worktree's name, bundle id, state file and socket.
- Each bundle carries the licences of the crates it links, and a crate published without a text fails `make test`.
- About names the bundle's version and commit.
- `make clean` removes a build folder cargo did not create, which it refused.

</details>

<details>
<summary>0ffd6030 The worktree menu in the header and on cards (17e, 15f)</summary>

- The detail header and board cards have the worktree's menu, the same one as its sidebar row.
- Rename from either opens the field on the sidebar's row, expanding the project or section that hides it.
- A long branch name in the header, or under a custom name, gives up its prefix before its leaf, and the header's names have tooltips.
- A test holds the quick switcher to listing no greyed command.

</details>

<details>
<summary>bb8ef785 One question at a time (17d)</summary>

- One question stands at a time in the whole app: a click for a second beeps, whichever window it is in.
- A question closes, answered no, as the worktree, project, tab, pane or window it is about goes.
- Linux draws its own alerts, which take Return and Escape.
- An alert a click in Settings can cause is shown over Settings while it is in front.

</details>

<details>
<summary>b2d351bf Signing the app bundle (19b)</summary>

- Bundles are signed with this Mac's own certificate where there is one, else ad hoc, under the hardened runtime and with the entitlements.
- `MULTISHELL_SIGN_IDENTITY` names another certificate, and `-` signs ad hoc without reading the keychain.
- The six crates only Linux links have their licence texts.

</details>

<details>
<summary>98c4cba9 The Review page and comment counts (13c)</summary>

- The Files panel has a Review page listing the worktree's comments by file, with their lines, state and scope.
- A click on a comment shows its card, outlined, in All changes where that is in front, else in the file's own tab.
- Tab titles, Files and Changes rows and All changes headers count the comments to send, and the Review glyph has a dot while any wait.
- A comment's menu has Delete or Dismiss, and the page has Clear sent.
- View > Review Pane opens it: Cmd+Shift+R on macOS, Ctrl+Alt+R on Linux.

</details>

<details>
<summary>d9fd1d3f Key releases, focus reports and mouse settings (3j)</summary>

- A program using the Kitty keyboard protocol hears key releases, repeats, lone modifiers and Caps Lock, and one that asks hears the pane gain and lose the keyboard.
- `macos-option-as-alt = left` and `right` tell the two Option keys apart.
- A pane shows the pointer its program names, a text one until then, and a right click selects the word under it or does what `right-click-action` says.
- `mouse-hide-while-typing` and `focus-follows-mouse` are followed; the keyboard never leaves a text field for a pane under the pointer.
- Dragging with Option held selects a rectangle; on Linux it takes Ctrl+Alt.
- Fixed: moving the keyboard back to an earlier pane hid the pointer while typing.

</details>

<details>
<summary>17beadb5 Panes as xterm-ghostty (19g)</summary>

- A pane's shell runs as `xterm-ghostty`, its terminfo entry written by the daemon, so bundles, debug runs, Linux and remote hosts all have it.
- A `term` line in the Ghostty config sets TERM; it was read but never used.
- The shells' startup files moved from a temporary folder, which macOS empties after three days, to the state folder.
- Fixed: starting a second copy of a build deleted the first one's shell files.

</details>

<details>
<summary>bdc649a7 Clicks at the prompt and in text (3j)</summary>

- A click in a command being typed moves the cursor there, unless `cursor-click-to-move` is off.
- Shift-click moves the end of a selection.
- A double click on a link selects all of it, as a right click does with the link key held; a triple click with that key selects a command's output.

</details>

<details>
<summary>99befa0c Every dialog listed and dismissed (17d)</summary>

- `multishell info` lists every alert, question, sheet, quick switcher and name field that is up, topmost first, an alert with its words
- `multishell ui dismiss` takes the topmost down, a question always answered no and the trust question put off
- A window shows one alert or question at a time and the rest wait behind it
- Fixed on Linux: an alert raised under a question replaced it and answered it no
- Fixed on Linux: with alerts up in two windows, only the last one drawn could be taken down

</details>

<details>
<summary>942c14b4 Project actions run (21a)</summary>

- The header's play button lists the worktree's actions with their keys and how each run stands, the user's own apart from the file's, and Edit Actions…
- An action also runs from Terminal > Actions, the quick switcher and its keys, in a tab of its name that its next run takes
- An action from an untrusted `.multishell.json` runs from nowhere, and is greyed under Review and Trust…
- An action whose tab is still in use is shown and not started again, until the restart question lands
- The daemon's protocol is now 35

</details>

<details>
<summary>f6ceeb32 A review handed to an agent as a note (13d, part 1)</summary>

- A worktree's waiting comments go in one Markdown file, and its mention is pasted at the chosen agent's prompt with Return left to the user; the picker and Send button come in part 2
- An agent on another host gets its file there, written by the host's daemon
- Comments are marked sent only once the pane's connection takes the paste, and one edited meanwhile stays waiting
- `multishell panes paste` answers false when the pane's host is away
- Fixed: a comment of three or more lines showed two on its Review row with no ellipsis
- The daemon's protocol is now 36

</details>

<details>
<summary>5138eca3 The GitHub workflow (19h)</summary>

- A push to main and a pull request run `make test`, `make lint` and a release build on macOS and Linux, with no secrets and nothing uploaded
- Linux runs in the image `Scripts/linux-run.sh` uses
- Written and not yet run, as nothing is pushed

</details>

<details>
<summary>4a79da71 An action's play mark (21a)</summary>

- Tabs, sidebar pane rows, board cards and switcher rows show the play symbol for an action's pane, and an agent's own mark once one is at its prompt

</details>

<details>
<summary>81d74977 Spoken labels for the sidebar, tabs and header (17h, part 1)</summary>

- A screen reader reads the header, menus, text fields, placeholders, file tabs, each tab group's position and where a dragged tab would land
- A worktree row offers Rename, Show Modified Files and Clear Auto Rename Failure, and a terminal tab Rename, as buttons inside it
- Not yet heard in VoiceOver or Orca

</details>

<details>
<summary>4531a112 Sending a review from the Review page (13d, part 2)</summary>

- The page's foot picks an agent, each listed with its tab and state, starting on the one last focused, and sends it every comment waiting
- The foot says what was sent and to whom, that there is no agent here, that the pane closed or that it took no paste
- An agent's state change redraws the foot and none of the page's rows
- Not yet tried on a real remote host

</details>

<details>
<summary>636e4a32 Restarting an action (21b)</summary>

- Picking an action whose tab is still in use asks before it stops what runs there
- The question goes once its tab or action does, and asks again under a renamed action's new name
- An action's open tabs follow its new name, and a removed action's are let go
- `info` and `ui dismiss` know the question as `action-restart`

</details>

<details>
<summary>1c988b7a Ghostty's key sequences, chains and key tables (3j)</summary>

- A pane honours every Ghostty keybind that acts inside it: sequences, chains, key tables, catch_all and the performable, unconsumed and all prefixes
- New actions adjust and scroll to the selection, copy a link or title, set the font size, search, and write the screen to a file
- The app's own keys win, except for those a sequence begun or an active table names
- Actions for tabs, splits and the window are read and do nothing yet

</details>

<details>
<summary>46c572d6 The helper's actions commands (21c)</summary>

- `multishell actions list WORKTREE_ID` prints a worktree's actions with their state and keys, then those waiting on trust
- `multishell actions run WORKTREE_ID NAME` runs one in the background; `--restart` ends what its tab still runs, and `--force` an agent working there
- The daemon protocol is 37

</details>

<details>
<summary>adeaade6 Spoken labels for the Files panel and file tabs (17h, part 2)</summary>

- A screen reader reads each Files, Changes and Search row with its change, line counts and matches, and each diff line in view with its number and staging
- A step to a change says that change's first line, and the find bar says which match is selected
- Review cards, the composer, notices, images and All changes headers are named
- Two-way switches and search options tell the system which is on
- Not yet heard in VoiceOver or Orca

</details>

<details>
<summary>da6664e5 Linux build and install from the Makefile (19c)</summary>

- make release builds the Linux app and its helper, and make install puts them under a prefix, ~/.local unless one is given
- The install adds a menu entry, the icon and a link to the helper in bin
- Built, installed to a scratch prefix and started in the Linux container; the menu entry and icon are not yet seen on a real desktop

</details>

<details>
<summary>74c581f3 The helper's review commands (13e)</summary>

- multishell review list, add, send and clear act on a worktree's review comments, the one their pane is in unless another is named
- review add reads the file again before it quotes its lines, and --removed comments on lines the file no longer has
- review send pastes into the agent the Review page shows, or the pane --to names; a file it cannot write is answered, not alerted
- The daemon protocol is 38

</details>

<details>
<summary>b6fc37e0 Ghostty keybinds for tabs, splits and the window (3j)</summary>

- A keybind line can open, close, step through, move and title tabs, split, step between, resize and equalize panes, and open the palette, Settings or full screen
- Each runs the menu item that does the same, so closing and quitting still ask
- close_tab:other, close_tab:right, new_split:left and new_split:up do nothing here; Docs/design/terminals/keybinds.md says why

</details>

<details>
<summary>9d7637f4 Spoken labels for Settings and the sheets (17h, part 3)</summary>

- Settings reads its headings, rows, values, captions and controls, dimmed ones as disabled, and sliders step for a reader
- Sheets and Linux's drawn alerts are dialogs named by their title, their fields by their rows
- An action on its Settings page moves up and down without the pointer
- Fixed: the (i) bubbles and Agent hooks' Show took only a mouse press
- Not yet heard in VoiceOver or Orca

</details>

<details>
<summary>41fce7b1 Conflicts sent to an agent (20c)</summary>

- Send Conflicts To in a worktree's menus: an agent there, its pane then shown, or a new agent tab
- The setting that sends an update's conflicts to the preferred agent in a new tab out of view
- `worktrees update` prints the pane it opened, and is refused in the alert's words where none opened
- Drawn menus have submenus
- Fixed: a global agent switch stayed on for a project with its own agent while All Projects named none
- Not yet seen on screen, nor run with a real agent

</details>

<details>
<summary>fbda3ac0 Every project icon Swift offered (16)</summary>

- All 387 icon names have a Phosphor drawing of their own, in place of 25 hand-drawn ones
- The icon is picked from Swift's grid: 14 groups under pinned headers, a bar that jumps to one, and the arrow keys
- Tint swatches have Swift's outline, checked disc for no tint, and ring
- New Project's keys in its tooltip and in the New Worktree sheet with no projects
- The grid stays inside the window, where Swift's could leave it, so it covers its own field

</details>

<details>
<summary>b65c0db2 Pull requests and CI runs read on each host (14a)</summary>

- The host's daemon runs its own gh and circleci, every two minutes, or each minute while a shown run is under way, only for projects in view with the app in front
- Branches are matched to pull requests and runs by the name they are published under
- A failed read keeps the last answer, with its age and the reason
- `worktrees show` prints pullRequest and ci
- The Integrations page says a repository is not on the service or has no configuration
- Tools are looked for again each minute, where Swift looked only at launch
- Protocol 39

</details>

<details>
<summary>0a8959d0 Spoken labels for the dashboard, the switcher and the Review page (17h)</summary>

- Dashboard columns and cards say their state, place, what the pane runs and its message
- A quick switcher row is said as an arrow reaches it, and typing says nothing
- The worker chip says each worker with its task, parent and failure
- A comment on the Review page has an undrawn Delete or Dismiss
- The play button says Working while an action runs, and a menu item its detail and keys

</details>

<details>
<summary>54e69c2c A helper for each system a remote host may run (19d)</summary>

- `make helpers` builds static musl helpers for Linux on x86_64 and aarch64, 10.8 and 9.1 MB, and one for Apple silicon
- The bundle and the Linux layout carry those built, and a release names those left out
- A build named for the host's system is installed there before the app's own helper
- The licence notices list musl

</details>

<details>
<summary>d314a07f Drawn characters and text lines (3m)</summary>

- Box-drawing, block, braille, Powerline and legacy computing characters are drawn by the app in Ghostty's shapes, so they fill their cells and join.
- Curly, double, dotted and dashed underlines, and overlines, drawn where the font's file puts them.
- A bar cursor straddles the edge between two cells, and cursors are one device pixel thick, as in Ghostty.
- `minimum-contrast` leaves the colours of characters that are pictures alone.
- A full screen of plain text paints in 1.39 ms of processor time, from 3.31 ms, and one of underlined text in 1.44 ms, from 8.01 ms.

</details>

<details>
<summary>79a66186 Settings pages as Swift's, first two parts (16n)</summary>

- The question about keys another command holds ends with a recording and not with any click, and one question shows at a time.
- Escape cancels a recording whatever is held, and a key typed in another window ends it.
- An empty Settings search has its glyph and hint, and `multishell.json` finds a project's Actions page.
- Agent pop-ups list what the host has and the chosen one, marked where it is missing.
- A greyed switch shows its stored position, and the flags field takes no typing while no agent is chosen.
- A Global value wraps to two lines and is spoken whole.
- An export whose write fails reads as any other failure.

</details>

<details>
<summary>b082e684 Menus, the New Worktree sheet and removals as Swift's (22e)</summary>

- An open menu and its submenus take the keyboard: arrows, letters, Return, Space and Escape, and a screen reader hears each item a key lights.
- The New Worktree sheet answers Return, Escape and Tab with no field focused, takes no input while it creates, and closes with its project.
- A failed hook says what it printed, then its exit status or the timeout it ran past. The daemon's protocol is version 40.
- A create where a removal is still running is refused in words of its own.
- Adding a project or refreshing its list selects nothing.
- A removal starts at once where the settings leave nothing to ask, and Force Deletion takes Return beside a Cancel.
- Only a project's own row opens its menu or starts its drag.

</details>

<details>
<summary>8dff63f0 Pull request and CI marks on worktree rows (14b)</summary>

- A row shows its branch's pull request and CI run, green only where the pull request would merge now, with a corner dot for conflicts or a queued merge.
- A click on a glyph opens the files panel on its page, which shows Files until those pages are built.
- The tooltip and a screen reader say the title, state, CI outcome, a commit that is not the local tip, and why either may be old.
- The worktree menu has Open Pull Request and Open in CircleCI, which open on this desktop whichever host the project is on.
- A shown pull request replaces the merged badge, and a crowded row drops its terminal count, then these glyphs, then its git state.

</details>

<details>
<summary>ab2186f1 The keyboard after a click, split or close (22e)</summary>

- A click on a tab, a strip's empty end, a split or a close gives the pane it ends on the keyboard; a press on a divider or an arrow leaves it where it was
- A program that fails as it starts keeps its pane, saying why, until a key closes it
- The quick switcher keeps its text while another app is in front, and a file chosen over the Agents Dashboard takes it down once it opens
- Escape puts a held tab back; a pane behind a worktree's stage is not seen; panes whose weights sum to under one fill their tab

</details>

<details>
<summary>74622817 The debug tools' switch and sampler (18a, 18b)</summary>

- View > Enable Debug Tools and `debug tools on|off` turn them on for the launch, and `info` says whether they are
- While on, CPU by thread, memory, disk, wakeups, open files, file events and frame times are read once a second and kept fifteen minutes
- `debug samples` and `debug memory` print them, each process under the tab that runs it

</details>

<details>
<summary>b2861530 The helper's install over a real ssh server (19e)</summary>

- Scripts/linux/ssh-install-check.sh starts sshd in the Linux container and installs the static helper over it: to a host with none, with another build's, with this one, and to a system no build is for
- An ignored test measures what each helper build costs as a host's daemon; musl's allocator is left open until it runs on an idle machine

</details>

<details>
<summary>ff134f03 The Files panel and file tabs under the pointer and keys (22e)</summary>

- A file's text scrolls sideways in its tab's own width until its widest line, measured as drawn, ends inside its column; a trackpad gesture moves the text or the rows, never both
- Escape empties the panel's filter, search and paths fields, and an ignored folder is read from disk each time it opens
- A file header in All changes cuts the folder before the name, and its buttons are 24 point squares that light under the pointer

</details>
