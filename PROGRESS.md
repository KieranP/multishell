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
- Step 4, the helper and its socket. `crates/multishell-cli` builds the
  `multishell` helper (Cargo names it `multishell-cli`; macOS's file system
  folds case, and the app's `Multishell` shares the folder). It speaks the
  Swift helper's socket protocol byte for byte: help and usage, `--version`,
  `info`, `quit`, `window size`, `debug screenshot`, `tabs open` and `select`,
  `config global set themeID`, and the reports `state`, `command-started`,
  `command-finished` and `relay`. Every other Swift command and subcommand
  exits 2 as not in this build yet. The daemon serves the socket in this
  build's state folder, sends each report to its pane's session (Waiting now
  shows as a ring around the dot), and forwards requests to the app, which
  answers them in `window_requests.rs`. Quitting shuts the daemon down,
  removing the socket and the shell integration's temporary folder. A tab can
  run a command through its shell, which then stays at a prompt.
  Docs/develop/rust-helper.md has the differences from Swift.
- Checked end to end on macOS and under Xvfb on Linux: the app in a scratch
  home and `TMPDIR`, with `MULTISHELL_UNATTENDED=1`, driven only by the Rust
  helper through `info`, `window size 1280 800`, `tabs open` with and without
  `-- printf`, a wrong worktree (exit 1), `tabs select`, `state attention`
  for a pane (its ring showed), `config global set themeID multishell.light`
  (the window turned light), window and pane screenshots, and `quit`. After
  the quit the socket and the integration folder were gone; the lock file
  stays, as Swift's did.
- Tests ported from Swift: the helper's CLI tests for the commands above,
  the socket client and server (31, all), the report bounds, the socket
  message source, and the app's answers where they are plain functions. A
  real zsh, bash and fish report through the built helper, and bash through
  one relay. The 42 SessionReports script tests are in
  `shell_integration/script_tests/session_reports_*.rs`.
- Swift tests not ported, by reason: the command is not in this build (open,
  panes, review, pr, ci, files, ui, worktrees, projects, debug log, samples
  and services, hook install, agent hooks, `help environment`, tabs other
  than open and select; about 150); they need agents (step 10: workers,
  turns, resumes, agent naming in the scripts, the pid ancestry walk, quit
  over a working agent); they need projects (step 5: other worktrees, cold
  sessions, worktree banners); there is no settings window, full screen
  command, alert or switcher yet; GPUI cannot tell a minimized window. The
  app's glue for resize, tab open and select, info and quit has no test:
  `crates/multishell` has no GPUI test context, so the decisions are plain
  functions with tests and the glue was checked end to end as above. The
  daemon dropping an answer for a helper that hung up has no outward effect
  to assert; `reply.rs` tests the hang-up watch itself.
- `make test`: 1409 tests on macOS, 1408 on Linux; `make lint` clean on
  both. `make run` now builds the helper first, so a run's bash and fish
  report too.
- Fixed while there: two step 4 script tests failed only on Linux. One
  wrote to fd 62 from dash, which takes no fd above 9; the other had zsh
  connect three times to a socket nobody accepted, which Linux blocks
  forever, and hung the Linux run for an hour.
- Step 4's review fixed, test first: the bash relay held lines in Rust's
  stdin buffer while its shell lived; socket errors read "(os error 2)" where
  Swift wrote "(2)"; `--version extra` pointed at `help --version`; and on
  Linux a report to an app whose listen queue was full hung past its timeout,
  since Linux answers a non-blocking connect there with EAGAIN.
- Step 5, projects. `crates/multishell-core` joined the workspace with the
  model, the store and the Swift-exact JSON encoder; the daemon's copy of the
  encoder went. The app loads this build's state file at launch, saves after
  each change in order off the UI thread and once at quit. Settings are typed.
  The sidebar lists the projects at Swift's sizes: add through the folder
  picker (the repository's main worktree, whatever folder was picked; a
  folder in none gets Swift's alert), remove through a right-click menu and a
  confirmation, reorder by dragging with Swift's insertion line, collapse by
  the chevron. A project whose folder is gone is dimmed and badged. The
  daemon answers what a folder is through git (`FolderKind`). The helper
  gains `projects list` and `projects add`; a theme set through it is now
  saved.
- Fixed test first: a written file was 0600 where Swift's were 0644, so a
  state or `.multishell.json` file was unreadable to others; the words audit
  missed a `t!` call rustfmt had wrapped after its parenthesis.
- Checked: a state file the Swift app wrote loads and saves back byte for
  byte, both in a test fixture and in the app under a scratch home (load,
  `quit`, `cmp`); setting the theme through the helper changed only
  `themeID`. Under a scratch home the helper added three repositories, a
  subfolder of a linked worktree (it named its main worktree's project) and a
  repository whose folder was then deleted (dimmed after relaunch, listed
  `isMissing: true`); a folder in no repository was refused, exit 1. The
  sidebar shot matches the Swift baseline's header buttons, section caption,
  row height, chevron, folder, + and footer; Swift's rows sit 33 pt lower
  under its Agents Dashboard row (step 10).
- Tests ported from Swift: state loading and saving (the store suite and a
  Swift-written fixture), project add, remove, reorder and collapse, the drop
  placement rules, the row's dimming, and the two helper commands' encoding,
  wording and refusals. Not ported: ProjectRowTests (SwiftUI's Equatable,
  which GPUI has no counterpart for); ProjectRowSlotTests (no fetch or state
  slot yet, steps 6 and 7); most ProjectRemovalTests (hooks, worktrees and the
  removal sheet, steps 6 and 17); the picker, menu, drag and alert glue
  (no GPUI test context). Unchecked on screen, since no agent may drive the
  desktop: the folder picker, the alert, the right-click menu and removal
  prompt, dragging, and the chevron's click.
- `make test`: 1266 tests on macOS and on Linux; `make lint` clean on both.
  The Linux shot (Xvfb, the same state with its folders made in the
  container) lays the sidebar out as macOS does, in DejaVu Sans.
- Step 5's review fixed, test first: a save widened a state file the user
  had made private (it now keeps an existing file's mode, as Swift's atomic
  write did), and a `null` setting set the whole state file aside where
  Swift read it as absent. It confirmed key order, save ordering, git's
  cleared environment and main-worktree resolution against Swift.
- Step 6, worktrees. The daemon lists a project's worktrees from git, adds
  one (a new or existing branch, at the default branch or a named start),
  removes one (to the Trash or deleted, by the setting) and deletes its branch
  last in a request of its own, and runs the four hooks through the login
  shell with Swift's variables, folders, timeout and Cancel. The app keeps
  worktrees, names, hidden ones and port blocks in the Swift state file,
  refreshes them at launch and on add, and gives each worktree its own tabs,
  made when it is first selected. The sidebar draws worktree rows under each
  project (state dot, monospaced name with its prefix dimmed, tab count) and
  the selected one's tab rows; the footer counts store worktrees and every
  worktree's tabs. The project row's + opens the New Worktree sheet; row menus
  offer New Worktree and Remove Worktree, whose prompt words the removal as
  Swift's did. A create or remove shows its stage in the detail pane, and a
  failed hook or removal holds it with the hook's output until Dismiss. Tab
  titles name a directory from the worktree's root (ShownPaneTitle). The
  helper gains `worktrees list`, `add`, `remove`, `show`, `rename`,
  `select`, `hide` and `unhide`, and `tabs open` takes any worktree.
- Fixed test first: a branch was kept when the project's checkout was
  detached; adding a worktree that was already there answered with the
  existing one instead of git's refusal; a failed stage's row showed the busy
  orbit rather than the failure; a hook's child that ignored the hang-up
  outlived Cancel and the timeout whenever the shell itself ended first.
- Step 6's review fixed, test first: a failed post-delete hook still let the
  branch be deleted (it is now kept, and the notice says so, as Swift's
  did); the repository's own default branch, when origin names one other
  than main or master, could be deleted; a refused Force Deletion said
  nothing; `worktrees add --existing` of a tag or commit reported failure for
  the worktree it made; on Linux, folders differing only in case compared
  equal, and a Trash entry with no info file made a removal delete outright.
  The sheet's backdrop now blocks clicks to the rows under it.
- Step 6's open review findings fixed, test first, each against Swift: the
  removal prompt no longer offers to delete the branch git names as the
  default; a create or removal with no hook set starts at git's step; a taken
  branch (or one a folder of it) and an already listed path are refused
  before the pre-create hook, in Swift's words; the post-create hook runs on
  in the pane after the sheet closes and the helper is answered (a 6 s hook
  held `worktrees add` 7 s, now 1 s); Force Deletion forces only while the
  branch is at the tip git refused, else `-d` judges it again; the sheet's
  Cancel stops a running `git worktree add`, or the index settle after it,
  and takes back the worktree, folders and branch it made.
- Checked under a scratch home on macOS: three scratch repositories added,
  three worktrees made through the helper (one selected, two in the
  background), a bad branch name and a duplicate refused, tabs opened in two
  worktrees (the shell starts in the worktree's folder),
  rename, hide refused for a main checkout, removal with `--delete-branch`
  (folder and branch gone, the other worktree's tabs kept). With hooks set
  in the state file: pre-create in the project folder with no port,
  post-create in the worktree with its block's port, pre-delete in the
  worktree, post-delete in the project, a failing pre-delete vetoing the
  removal with its stderr on the stage pane and the worktree kept. The
  sidebar shot lines up with the Swift baseline's worktree rows: dot at
  40 pt, name at 54 pt, the same row height and tab-row indent, footer
  "6 worktrees · 4 terminals". Swift's git badges, merge glyph and Agents
  Dashboard row are steps 7 and 10.
- Tests ported from Swift: worktree list parsing and the main-worktree
  rules, adding (new and existing branches, start points, a refused add put
  back), removal and branch deletion (merged, unmerged, forced, checked out),
  hook scripts (variables, folders, timeout, stop, output after the profile),
  port blocks, refresh (new worktrees, ones git dropped, one mid-removal),
  hiding and renaming, the removal prompt's decision and wording, stage
  wording, sort's trunk rule, ShownPaneTitle, the worktree placeholder, and
  the helper's worktree commands' parsing, encoding and refusal wording.
  Not ported: the New Worktree sheet's Based-on, agent and typed-branch
  tests (those controls are not built); file lists and `.multishell.json`
  hooks (step 17); status, merge and pull request reads in removal and the
  row's badges (step 7); agents on create (step 10); path claims, held
  removals and a create waiting on a removal (not built); the SwiftUI row and
  field tests (no GPUI test context).
- `make test`: 1362 tests on macOS, 1367 on Linux; `make lint` clean on
  both. The same helper script under Xvfb in the container gives the same
  results and hook log, and its sidebar shot lays out as macOS's. There the
  shown window opens a terminal on each selected worktree, as
  opensTerminalOnSelect asks; macOS's unattended window is never drawn until
  shot, so it opened none.

- Step 7, git state. Each host's daemon now reads what the badges need:
  `git status` with the line counts (tracked numstat against `HEAD` or the
  empty tree, untracked files counted by reading them, within Swift's caps
  and memo), ahead and behind, ↑ past the default branch for a branch with
  no upstream, the default branch and each branch's last commit from one ref
  scan, and merged-branch verdicts (reflog, patch ids, gone upstream, in
  Swift's order). It watches each worktree and common `.git` with `notify`
  (FSEvents, inotify), folds and routes changes as Swift did, skips changes
  git ignores, paces reads by their cost, reads only wanted rows and only
  while a window is in front, and keeps a sixty-second round (five seconds on
  a shared volume). git runs with Swift's forced config. The app sends the
  watch an order whenever the workspace or the front window changes and
  takes its events: row statuses, branches, merges, a project folder going
  and coming back (replacing the launch-only check), and a worktree list to
  refresh after a checkout or an outside `git worktree add`. Worktree rows
  draw the lock, the merged glyph and `+N −M ~K ↑a ↓b`, dropping the tab
  count, then the file count, then the arrows when crowded. The removal
  prompt adds the merge note and leads with Remove with Branch for a proven
  merge. `worktrees show` reads git first and adds `status` (with
  `summary`), `isStatusFresh`, `merge`, `mergedInto` and `lastCommit`.
- Fixed test first: the trunk row and the removal prompt's trunk check read
  the default branch setting as typed, so `origin/develop` never matched the
  `develop` worktree; both now take the branch git's scan resolved, as Swift
  did. Each project's merge reads had a width of eight of their own; one
  width is now shared across the watch, as merged-branch.md says.
- Step 7's review fixed, test first: a project missing when first watched
  never had its git directory found when it came back, so its worktrees,
  commits and checkouts went unseen; with no git on the daemon's `PATH` a due
  branch scan woke the watch at once forever; a folder that could not be
  watched was recorded as watched and never tried again; a fetch run in a
  linked worktree, finding nothing, re-read every row of the project; a read
  begun before a worktree was forgotten could still count once a later read
  had failed. The prompt's button order became a tested plain function.
- Then, test first: a cramped worktree name now gives up its prefix before
  its leaf, as Swift's BranchNameText did: whole, then `…/leaf`, then the
  leaf cut in its middle; the row keeps `abc…` of it in the monospaced face
  before a badge drops, where it measured three of the UI face's `m`. Reads
  are throttled as Swift's were, each width shared across the watch: four
  branch scans and eight status reads at once (a read's cost timed from its
  slot), and MergeReadLog's budget: a round re-asks moved verdicts until
  their last costs reach 2 s across its projects, always one a project,
  never-read branches first, and a tick with re-asks left over starts
  another round.
- Checked under a scratch home on macOS (.build/screenshots/step7/, the
  capture fixture through `fixture7.sh` and `shoot7.sh`): `worktrees show`
  gave the Swift baseline's `+16 −10` for feature/search and `+1 −1` for
  chore/types. Made outside the app while it ran, a lock, a new worktree, a
  commit and a merge pushed to the fake origin each showed in the sidebar
  within four seconds with no helper call: the lock glyph, the new row, ↑1
  on chore/types and the merged glyph on feat/landed (`merge: merged`,
  `mergedInto: origin/main`). Moving the site project away dimmed it
  (`isMissing: true`); moving it back cleared it. Against the Swift sidebar
  shot the badge sits where Swift's does in the same colours; the
  differences are the PR and CI glyphs (step 14) and the agent states
  (step 10). Two long branches show the cramped name's forms: `…/` and the
  leaf, and a leaf cut in its middle. The same scripts under Xvfb in the
  container (`linux-shoot.sh`) gave the same counts, verdicts and presence,
  and the same sidebar in DejaVu Sans, whose wider badges leave
  feature/search as `…/search`; there the shown window opens a shell
  on each selected worktree, as at step 6.
- Tests ported from Swift: StatusEntry, WorktreeStatusParser, the numstat
  rules, UntrackedLineCounter, WorktreeGit+Status (+Changes, +Unpushed),
  BranchRef, DefaultBranch, the branch scan, the reflog, cherry and merged
  parsers, WorktreeGit+Merges and its ambiguous names, ReadWidth,
  StatusReadLog, StatusReadPace, FileChangeTargets, IgnoreVerdicts and
  ignored paths, the worktree records (reftable included, skipped where git
  predates it, as the container's 2.39 does), ReadsWriteNothing for the
  status read, GitStatusBadge, GitStatusBadgeFit, WorktreeStatus+Badge and
  WorktreeMergeState. The AppModel status, branch scan, directory watch and
  polling suites became nine tests of the daemon's watch over the
  in-process protocol, and the app's wanted-row rule tests, MergeReadLog,
  and BranchNameText's three forms. Not ported: the Overtaken, RemovedProject,
  WhileBeingWritten and refresh-race tests, whose races the watch's single
  loop and read tickets replace; FileChangesTests (the Files panel, step
  11), RevealedRows and VisibleRows (no filter or board); Fetch,
  PublishedUpstreams, FallbackUpstreams and UnfinishedUpdate (step 14);
  ProgramStatus and CI words (steps 10 and 14); RealWatcherProbe, whose
  FSEvents check the watch tests make through `notify`.
- `make test`: 1528 tests on macOS, 1533 on Linux; `make lint` clean on
  both.

- Step 8, remote hosts. `multishell daemon` serves one host's daemon on
  `daemon.sock` beside its build, keeps its shell integration there (0700,
  emptied at start), and ends ten idle minutes after its last connection and
  last running program. `daemon --stdio` relays ssh's standard streams to it,
  starting it in a session of its own where none listens. The app reaches a
  host with `ssh -T` in batch mode, probes `uname` and the builds there, copies
  its own build to `~/.multishell-server/<id>/multishell` (the first 16 hex
  digits of its sha256) when missing, and keeps the connection: at once after a
  drop, then after 1 s doubling to 30 s. A build for another system comes
  from `multishell-<os>-<arch>` beside the app. Each project has a host, set by
  New Remote Project (the header's globe) or `projects add --host`; its row
  names the host and says connecting, copying or unreachable (clicked, ssh's
  words). Worktrees, hooks, ports, git state and terminals route to the
  project's host; panes reattach to their session after a drop and leave it
  running when the app quits. The host's helper answers through the app that
  connected last. PROTOCOL_VERSION is 4: paths travel as a string when UTF-8,
  else as bytes, and a reply that cannot be encoded fails only its request.
  New design file: Docs/design/remote-hosts.md.
- Leftovers fixed: the non-UTF-8 frame panic (seen failing on Linux first);
  git's paths read as bytes (an untracked non-UTF-8 file counted 0 lines
  before, seen failing on Linux); the pre-delete hook's folder check runs on
  the daemon; a remote project is watched and checked for missing by its
  host's daemon; the long-lived daemon's integration folder left `/tmp`.
- Fixed test first while checking it: a relative `PATH` entry gave ssh as a
  relative path, which failed once the spawn changed directory
  (`find_executable` now answers absolute); the relay's `io::copy` splices on
  Linux, and a splice waiting on an empty pipe held its lock, so sshd's write
  into the pipe hung in D state and the relay never passed on the hello; it
  now reads and writes plainly. A shutdown request left a host daemon serving.
- Step 8's review fixed, test first: `cat` ends quietly on a cut connection,
  so a copy cut short was renamed in as the build and the host stayed
  unreachable on it; the install now checks the length before the rename. A
  `~` worktree folder setting led to this machine's home for a remote project;
  the daemon's hello now gives its home and the plan uses the host's. A host
  whose last project was removed was never sent an empty order, so its daemon
  went on watching the project. The rest is listed in TODO.md.
- Checked against the Linux container running sshd
  (`Scripts/linux-ssh-host.sh`, a scratch key and config passed with `-F`;
  `.build/screenshots/step8/shoot8.sh`). From the macOS app under a scratch
  home: `projects add /home/dev/code/widgets --host linux-box` copied the
  Linux build to the host (0700 folder), listed both worktrees, read
  feature/remote as `+4 −1 · 1 modified · 1 untracked`, and ran a terminal
  there printing `tick N on Linux aarch64`. Killing the app's ssh: a new one
  started within a second, the pane went on from the host's screen with no
  tick lost, and git state read the same. The host's own helper, in an ssh
  shell there, listed the project, and `projects add` in its worktree
  answered with the same project. After
  quit the host's daemon and the shell were still running. The same script
  from a Linux app under Xvfb (`linux-shoot8.sh`) gave the same, copying its
  own build. Shots in `.build/screenshots/step8/macos/` and `linux/`.
- Step 9, groups and splits: a tab splits right or down (strip buttons,
  Cmd+D and Cmd+Shift+D, Ctrl+Shift+D and Ctrl+Alt+D off macOS), dividers
  drag between panes and between groups down to 80 points a side, and a tab
  dragged onto a band down a group's edge makes a group on that side. Tabs
  drag between groups with an insertion line and onto a worktree row of the
  same host. Pane and group focus keys walk in reading order and wrap; the
  focused pane has the ring and the others fade by the theme's inactive pane
  opacity; sidebar pane rows carry the split badge. Tabs, panes and groups
  are kept by the core store and saved to the state file as Swift wrote
  them; the app's own tab list is gone. A pane's id is its daemon session's,
  so a relaunch reattaches to a remote program still running. The helper
  gained `panes split`, `select` and `close`, `tabs close`, `move` and
  `resize`, and `worktrees resize-groups`. New modules: core `store/tabs`,
  the app's `tabs/` `group_view`, `navigation`, `open_panes`, `split_drag`,
  `split_math` and `tab_drag`, `window_requests/pane_requests`, and the
  `split_divider` and `empty_drag_preview` components.
- Fixed test first while checking it: a tab could move by `tabs move
  --worktree` to a worktree on another host, where its shell does not run.
- Step 9's review fixed, test first: a worktree selected while its stage ran
  never got its tab area once the stage ended; `worktrees list` counted panes
  as `tabCount`; a strip's split button in an unfocused group left the
  keyboard in the other group; a tab moved to another worktree did not bring
  that worktree into view; a divider drag ended after a pane closed could
  save its weights onto another split of as many children; `tabs move X
  --before X` was refused where Swift answered done; `panes split` refused
  an agent before a missing tab. The unproven one is listed in TODO.md.
- Checked: `.build/screenshots/step9/shoot9.sh` set up capture.sh's groups
  and splits on the fixture, resized, quit, relaunched, closed a pane and
  joined the groups, on macOS and under Xvfb (`macos/`, `linux/`). Against
  the Swift baseline the strip, split, ring and divider sizes match; the
  differences are the right group's parser.rs file tab (step 12), the agent
  marks and dashboard (step 10), the header's play button, menu and Files
  toggle, and tab counts in the sidebar, since this fixture leaves
  opensTerminalOnSelect on where capture.sh turns it off.
  The strip's buttons had sat at the strip's far end; they follow the tabs
  now, as Swift's do. `shoot9-remote.sh` split and grouped three ticking
  programs on the Linux container over ssh; after quit all three ran on, and
  the relaunched app showed each at tick 17 in its place (`remote/`).
- Swift tests ported: the store's TabGroups, Panes, ClosedTabSuccession,
  CrossWorktree, Focus and TabTitles suites, PaneNode editing, SplitMath and
  its sizes, PaneSplitIdentity, TabDragState, the helper's pane commands and
  calling pane. Not ported, by reason: the AppModel control suites (Panes,
  SplitOrders, TabMoves, Resizing) and the AppModel tab suites (TabDrag and
  Drops, PaneFocus, TabGroups, TabMoves, TabActivation) need a GPUI window
  and were checked through the helper instead; the FileTabs and AllChanges
  variants wait for step 12; AccessibilityText+TabStrip waits for
  accessibility labels; UIMetricsTests and View+InAppDragSource test AppKit.
- Checked: `make lint` and `make test` on macOS (1653 tests) and in the Linux
  container (1659), both counts taking in the highlight and process crates,
  which the working tree's Cargo.toml lists as members. One full macOS run,
  under load from a parallel build, timed out two daemon session tests; they
  passed alone and in the next full run.
- Before the step 9 commit: the selected worktree's header, as Swift's
  WorktreeHeader drew it (project icon, project › name with the branch
  prefix dimmed and the leaf in the highlight colour, a renamed worktree's
  branch, and the folder cut at its start or hidden below eight letters);
  its fit is a plain function with WorktreeHeaderTests' cases. And the
  workspace now settles areas, panes and focus when the store or a stage
  changes, not in `render`: a hidden macOS window drew only for a
  screenshot, so a selection change opened no first tab there while Xvfb's
  did, and the same fixture gave different sidebars. No GPUI test harness
  reaches that; the shot pair showed it, and after the change both
  platforms' groups-and-splits shots have the same counts (8 terminals).
  The line measure moved from the sidebar to `text_width.rs` for both.
- Step 10, agents: each host's daemon keeps every session's agent state,
  Swift's SessionStates rules ported whole: reports, workers and their
  roster, program holds from OSC 7501, pid polls and failed-worker sweeps, and
  a report naming only a directory marking the deepest watched worktree. The
  app draws the summary it is sent (state, age, message, workers, agent,
  conversation) and posts banners from `SessionNews` and `WorktreeNews`;
  PROTOCOL_VERSION is 5. The helper gained `agent-hook` (always exit 0; the
  retired `claude-hook` is silent), `install-agent-hooks` and
  `remove-agent-hooks` with every agent's hook files, the `--pid` ancestry
  walk, `board list`, `ui show` and `hide`, `debug report` and `debug
  notifications`. Tabs open with an agent from the catalogue or the custom
  command, found on the host's login PATH and resumed by conversation id; a
  busy agent refuses `tabs close`, `panes close` and `quit` without
  `--force`. The Agents Dashboard and its sidebar row, the tab and pane-row
  marks with the worker chip, notifications and the Dock badge, and Auto
  Rename (`worktrees auto-rename`) run on local and remote worktrees. New
  modules: the daemon's `sessions/agent_states/`, `state_wakes`,
  `worktree_states`, `agent_hooks/`, `agent_detection`, `agent_requests`,
  `auto_rename/`, `bounded_run`, `login_environment/` and
  `git/rename_material`; the app's `agents/`, `notifications/`,
  `agent_launch/`, `worktrees/auto_rename`, `sidebar/agents_row` and
  `pane_row`, `window_requests/board_requests` and the `knob_toggle`
  component; the helper's `agent_hooks`, `commands/board` and `commands/ui`.
  Core files that joined: `agents*`, `shared/agents*`, `shared/hooks*`,
  `integrations*`, `resources/opencode`, `model/workspace/agent_settings`,
  `store/agent_sessions` and `shared/json/key_order`; `sessions*` was
  deleted.
- Fixed test first while building it: a report line too long for the socket
  kept its `out` list and lost the report; a question asked through a
  permission message posted the permission banner; split panes were numbered
  in tree order, not Swift's reading order, on sidebar rows and board cards;
  board cards drew a line taller than Swift's (GPUI's 1.618 line height,
  now SF's 1.2 through `TEXT_LINE_HEIGHT`); a card's branch too long for its
  line was cut mid-letter where Swift's gave `…/leaf`, so the card now fits
  it with the sidebar's `branch_name_form`; the hook-printing CLI test gave
  its two runs different data folders, which failed on Linux; the app's GPUI
  tests had no `TestAppContext` on Linux.
- Step 10's review fixed, test first: a worktree's own Done never cleared
  (the app now tells each host which worktree is looked at,
  `SetSeenWorktree`); a `reportPaneState` request or a wire `Report` skipped
  the report's bounds, so a resumable id such as `--dangerously-…` reached a
  relaunch; hook files sorted keys by bytes where Swift's JSONSerialization
  sorted them case-blind and by number; board cards kept stale git counts; a
  removed worktree's reported state and Auto Rename failure came back with a
  worktree made at the same path; a removal refused or cancelled stopped the
  worktree's Auto Rename, and one removed outside the app left it running;
  dismissing a failed post-create hook never opened the held-back first tab;
  a card or banner left a collapsed project collapsed; pid 0 or below read as
  alive for good; a directory with `..` marked the worktree it climbed out
  of; a helper path holding `"`, `$` or `\` broke the hook line; Auto Rename
  spawned its agent after a stop that came during the git reads. The rest
  are in TODO.md.
- Swift tests ported: SessionStates and its extensions (Workers, Program
  Status, ResumingAgents, BackgroundWorkers, WorkerPrompts, ClaudeCapture,
  RosterLimit, BackgroundShells), WorkerRoster, ProgramStatusRecords,
  PromptAgents and most of AppModel+ProgramStatus and +SessionReports as
  keeper tests (382 in all); the agent integrations and hook files (147),
  OpenCodePlugin under node (100), the CLI's AgentHookReports and
  HookInstallation; the board, workers, notification policy and log,
  elapsed, layout, pane-row fit, marks and cards (85); rename material,
  Auto Rename reply, failure, prompt and choice, launch arguments, agent
  settings and the default tab. Not ported, by reason: SessionStates'
  aggregation and key pruning (the app's, checked by the new workspace
  tests); app routing, banner wording and focus policy in the AppModel
  suites (no Swift-style harness; the GPUI tests and the helper cover the
  paths that changed); Notifications and NotificationSettings (banners need
  a bundle, settings wait for step 16); accessibility (GPUI has no tree);
  board-only pid polling (the daemon polls always); OneShotRunner (replaced
  by bounded_run's); the sheet and dialog UI tests (not built); the Codex
  trust note and displayPath (nothing calls them).
- Checked: `.build/screenshots/step10/shoot10.sh` set capture.sh's agent
  states through `debug report`, then ran fake Claude and Codex binaries
  that report through their installed hooks and OSC 7501, quit with agents
  busy, relaunched them by conversation id and ran Auto Rename, on macOS and
  under Xvfb (`macos/`, `linux/`), all in a scratch HOME. Against the Swift
  baseline the dashboard's columns, cards, chips and sidebar row match; the
  differences are the sidebar's missing PR and CI badges (step 14), which
  leave room for `feature/search` whole where Swift fell back to `search`,
  the header's globe button (step 8), and tab counts, which the fixture's
  extra shells raise where Swift's had file tabs (step 12).
  `shoot10-remote.sh` installed Claude's hooks with the container host's own
  helper and ran two fake agents there over ssh; the board showed one
  waiting on Bash permission and one working with two workers, both on the
  remote worktree, and `tabs close` was refused while one worked
  (`remote/`).
- Step 10's leftovers fixed, test first: a reconnected host was never told
  the shown worktree again, so a Done landing there stayed; worktree states
  that came before their listener registered were lost (the client now keeps
  each worktree's state for a late listener); a narrowed watch order left the
  dropped worktrees' states standing; a directory report before the app's
  first watch order was dropped (now kept, up to 64, for it); Auto Rename's
  reader thread blocked for good on a child left holding the agent's output,
  and kept the whole output (now a task, stopped 250 ms after the exit, 1 MiB
  kept); a long commit subject could take the prompt past Linux's 128 KiB
  argument (each subject is cut at 300 bytes); a SessionChanged heard after a
  later one in the batch read the later summary, leaving a finish's runtime
  on the next finish; the hidden board's clock kept waking it; a pane row with
  a chip and no state cut its title 7 px early (the spacer's gap went
  uncounted); the `ui` and `debug` refusals listed fewer words than Swift's.
  The fix's own regression, ssh's errors no longer read once its program was
  let go of, was caught by a test before it shipped. Without a test: the
  window's notifications now start from its active state, as GPUI's test
  platform always delivers the first activation. Checked and left: a failed
  `FindAgents` and `install-agent-hooks --print` with no home, as TODO.md
  says. Step 6's `a_stop_while_the_new_index_settles_takes_the_worktree_back`
  failed one run in eight on Linux, when its checkout landed in a second's
  last 100 ms; it now starts just after a second turns (16 of 16 passed).
- Checked: `make lint` and `make test` on macOS (2463 tests) and in the Linux
  container (2467). Two macOS runs failed a session launch with
  `Unknown error: -6`, a flake the step 8 commit shows too (TODO.md).
- No `unsafe` and no panics outside tests, enforced: workspace lints deny
  `unsafe_code`, `unwrap_used`, `expect_used`, `panic`, `unreachable`, `todo`
  and `unimplemented`; `clippy.toml` lets tests use the first three, and
  `tests/` crates and `multishell-test-support` allow them at the crate root.
  Before, the non-test code on macOS held 59 `unsafe` blocks, 19 `expect`, 5
  `panic!` and 2 `unreachable!` (Linux added 6 `unsafe` and 1 `unreachable!`);
  now none, with no allowed exception. Spawning moved to `tokio::process`
  with `pty-process` (a session's program and its controlling terminal) and
  `process-wrap` (`ProcessSession`); exits are tokio's; sockets, polls,
  locks, signals and termios go through rustix; the macOS process table
  through `sysinfo`; local time through `jiff`; the relay catches its
  signals through `signal-hook`. Panics went to let-else, types that hold
  only good values (`our_group` returns the object, the hook file renders a
  `Map`), and propagated errors (`encoded_line` returns a `Result`).
- The session launch flake (`LaunchFailed("Unknown error: -6")`) was not
  `posix_spawn` after fork: labelled, it came from the pty's open, XNU's
  `EREDRIVEOPEN` leaking. The open is retried up to five times on it. Loop of
  `tests/sessions.rs` on macOS: 9 of 40 runs met it before, 3 of 12 with the
  new spawn and no retry, 0 of 80 with the retry. That loop also turned up a
  test race, output landing in the attach's snapshot, shown by delaying the
  attach and fixed in the test; and a rarer "went quiet" failure, seen
  before and after, left in TODO.md.
- Checked: `make lint` and `make test` on macOS (2065 tests) and in the Linux
  container (2073), both with the deny lints on.
