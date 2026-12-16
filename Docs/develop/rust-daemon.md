# The daemon

Everything that touches a machine's files, processes and git runs in a daemon,
and the GPUI app is a client of one daemon per machine. On this Mac or Linux box
the app runs the daemon inside its own process. Another machine runs it as
`multishell daemon`, reached over the user's own `ssh`, so agents can work on
worktrees on other boxes with the whole app working on them.

## What runs where

| Daemon, one per host                                        | App, one per desktop                                     |
| ----------------------------------------------------------- | -------------------------------------------------------- |
| Ptys and shells, with a libghostty-vt per session for state | Rendering, input, the libghostty-vt each pane draws from |
| Session states, agent detection, reports, workers, hooks    | Windows, views, themes, settings, shortcuts              |
| Git reads, the watcher, paced reads, worktree create/remove | The workspace state file (projects, tabs, groups)        |
| File reads, the Files panel's lists, search, image bytes    | Notifications, the dock badge, opening URLs and editors  |
| Pull request and CI reads (`gh` runs where the repo is)     | Which host each project lives on                         |
| The helper's socket on that host                            | The daemons it connects to                               |

A rule decides the edge: anything that must read the worktree's machine is the
daemon's; anything a person sees or that belongs to the desktop is the app's.

## What flows to the app

- **Agent status.** An agent on a host runs its hooks there; each calls that
  host's `multishell`, which reports to that host's daemon over its socket. The
  daemon applies the report to the session and sends the change to every app
  subscribed to it. OSC 7501 and OSC 133 from the session's own output take the
  same path.
- **Git state.** The daemon watches the worktrees the app names and sends what
  git says of them, paced as design/worktrees/watching-and-status-reads.md says.
  The app never watches a remote folder, and reads it only by asking.
- **Git for a folder.** Adding a project asks the daemon what a folder is: gone,
  no repository, or a repository and its main worktree. The daemon runs git with
  the repository-locating variables and the locale cleared, so the app's
  environment never redirects it and its output parses in English.
- **Requests only a window answers** (`ui show`, `debug screenshot`, a
  notification's click target) go from the host's daemon to the connected app.
  With no app connected, the helper is told so, as it is today when the app is
  not running. The last client to ask for window requests gets them.

## Crates

- `crates/multishell-daemon`, a library with no GPUI: the per-host work above,
  the protocol, and the helper's socket server. The app links it to run the
  local daemon in-process.
- `crates/multishell-cli`, the `multishell` binary: the helper's requests, and
  `multishell daemon` to run the library on a remote box. One binary is all a
  remote host needs. Docs/develop/rust-helper.md covers the helper.

## The protocol

- **Frames**: a length, a kind, a body. Control bodies are JSON through serde,
  so a capture reads in a terminal; a pty's output travels as raw bodies tagged
  by its session, with no base64. A reply has no raw body, so a screenshot's PNG
  and an image tab's copies go base64 in their JSON, a third larger.
- **A body past 16 MiB goes in parts** (version 6): leading `Part` frames of 16
  MiB, joined to the next frame, so a large window's screenshot reaches the
  helper. Past 256 MiB a frame fails alone, as one JSON refuses does.
- **Shape**: requests with ids and their replies; subscriptions that stream
  events (a session's state, a worktree's git status, a watched folder); and
  per-session byte streams in both directions.
- **One code path locally and remotely**: the in-process daemon talks the same
  frames over an in-memory duplex, so every local test runs the wire format.
- **Versioned**: the first frame on a connection names the protocol version, and
  a mismatch stops the handshake. Version 4 carries paths as bytes, and the
  daemon's hello its home, which a `~` worktree folder expands to. A remote host
  never runs another build, as below, so a mismatch there means a stale socket,
  not a choice to offer.
- **Paths are bytes.** A path that is UTF-8 goes as a JSON string, any other as
  `{"bytes":[…]}` (`protocol/wire_path.rs`). A value JSON refuses fails its own
  request with `Unencodable`, never the process or the connection. Git's paths,
  its arguments, a hook's `cd` and a Trash entry's name are bytes too. The state
  file keys a worktree's port, tabs and name by its path as JSON text, as
  Swift's did, so a worktree git lists at a folder that is not UTF-8 is left out
  of the sidebar rather than failing every save.

## Worktrees

- **Requests**: `ListWorktrees`, `NewWorktreeBranches`, `BlockingBranch`,
  `AddWorktree`, `JudgeRemoval`, `RemoveWorktree`, `RemoveBranch`,
  `RemovalFacts`, `RunHook` and `StopOperation`. All but the last run off the
  connection's read loop, so a slow git or a hook never holds up a pty.
- **`JudgeRemoval` goes before the pre-delete hook**: refused over work held
  there, or told another directory took the path, where no hook runs.
- **The branch goes last, in its own request.** Swift deleted it after the
  post-delete hook; one removal request would have run it before. `RemoveBranch`
  keeps a branch the project's checkout is on and the one origin names as its
  default, and a detached checkout keeps none. A refusal carries the branch's
  tip; Force Deletion forces only while it is still there.
- **A refused or stopped add deletes a branch it made**, unless git lists the
  worktree. A stopped one also force-removes the worktree git had begun, and the
  folders it made that are empty. A worktree listed before git ran, or on
  another branch, is never taken as this add's, so adding one twice is refused.
- **Hooks** run through the host's login shell, as Swift's did, with
  `MULTISHELL_PROJECT_PATH`, `_PROJECT_NAME`, `_WORKTREE_PATH`, `_BRANCH` and
  `_PORT` (unset before a worktree has a block). A timeout hangs up on the
  hook's group, then kills it 3 s later; Cancel stops it the same way.
- **The Trash**: macOS moves a removed worktree with `NSFileManager`
  (`objc2-foundation`), which uses the account's Trash whatever `HOME` says.
  Linux moves it to the freedesktop home trash. A volume with no Trash, or the
  setting off, deletes outright.

## Git state

- **`WatchGit`** carries the whole order each time: the host's projects, their
  worktrees with branch and whether each is wanted, the counting setting and
  whether a window is in front. A whole order rather than changes, so the daemon
  never holds a list that drifted from the app's.
- **One watch per connection**, made by its first `WatchGit` and ended with the
  connection.
- **Events**, under `Event::GitState`: `Status` when a row's counts change,
  `Branches` (the resolved default branch and each branch's last commit),
  `Merges`, `ProjectPresence` and `WorktreesChanged`, the last for the app to
  list the project again after a checkout or a worktree made outside it.
  `FilesChanged` (version 9) names the paths a batch touched in a worktree,
  relative to it, or none for a git change, so a file tab re-reads on an edit
  that left the counts alone. It goes ahead of the front and ignore guards.
  `SharedSettings` (version 13) carries a project's `.multishell.json`, checked
  by date and size on each batch and tick whatever is in front.
- **`ReadSharedSettings`** (version 15) reads and confines that file now,
  watched or not, for a create or a removal about to use it.
  **`WriteSharedSettings`** (version 17) replaces it whole for Export, answering
  with it as read back. `Services` carries a project's pull requests and runs,
  as rust-services.md says.
- **`ReadStatus`** reads one worktree now, past the pace and in the background,
  for `worktrees show`. `None` where git failed or the connection has no watch.
- **The watcher is the `notify` crate**: FSEvents on macOS, inotify on Linux. It
  is armed on a thread of its own, as inotify walks every folder of a recursive
  watch and a stalled mount would hold up a runtime thread. git runs with
  `column.ui`, `log.showSignature` and `status.showUntrackedFiles` forced
  through `GIT_CONFIG_COUNT`, as merged-branch.md says.

## The Files panel

Version 8 added these, each run off the read loop.

- **`ListFiles`** answers a worktree's paths, ignored entries, changes and
  counts in one reply, so the tree and its footer come from one read. The order
  carries the base (`HEAD` or a branch), the counting setting and whether to
  list ignored entries; `NoGit` where the host has no git.
- **`ReadFolder`** lists an ignored folder's entries from disk, a link counting
  as a folder only where it leads to one inside the worktree.
- **`SearchText`** runs `git grep` and answers the whole list once, or git's
  refusal; a `StopOperation` with its id ends git and answers `Stopped`.
  Docs/design/files/project-search.md says why each part went its way.

## File tabs

Version 9 added these, each run off the read loop.

- **`OpenFile`** answers what a click opens a worktree's file as: `Text` or
  `Image` at the path its links lead to, `DefaultApplication` for a PDF, or
  `Refused` for a file that is no text, gone with no copy in git, or behind a
  link leading out.
- **`ReadFile`** answers the file on disk against its committed side, the order
  carrying the base (`HEAD` or a branch) and the diff algorithm: rows with their
  numbers and staged marks, both image copies' bytes, or a notice (`Binary`,
  `Missing`, `TooLarge`, `Unreadable`), whether the file is gone, and what the
  change did to it: added, deleted, modified or nothing.
  Docs/design/files/file-tabs.md and image-tabs.md say why each part.

## Agent hooks

Version 10 added these, each run off the read loop.

- **`ReadAgentHooks`** answers each agent's hook file and whether ours are in
  it, current or an older build's, found in the login shell's environment, as
  the agents find them. `ChangeAgentHooks` installs or removes one agent's and
  answers the same list, or a refusal the app words, naming the file.
- **Each file carries what an install writes** (version 11), for Settings' Show
  to display and copy. The host makes it, as it names that host's helper link.

## Editors

- **`HasFolder`** (version 19) says whether anything is at a worktree's path,
  starting no git, before the app shows it.
- **`OpenLink`** (version 18) judges a path or `file:` URL clicked in a pane on
  the pane's host: a text file with its line and column, what a default app may
  open, or a refusal. Docs/design/terminals/links.md has the rule.
- **`FindEditors`** (version 12) answers the catalogue editors whose command is
  on the login shell's PATH. The app adds the applications Launch Services knows
  by bundle id, a lookup the daemon, with no AppKit, cannot make.
- **`RunEditor`** (version 14, its place 16) runs an editor's own command on a
  worktree or a file, at a line and column where one is given, through the
  project's shell, and answers as it ends, which may be as the editor closes.
  The app asks only this machine's daemon.

## Terminals across the wire

The daemon keeps each session's libghostty-vt as the truth: it sees OSC 133
marks, OSC 7501 program status, titles and bells where they happen, so state
dots and agent states come from the host whatever the app is doing. On attach it
sends a snapshot of the screen and scrollback as VT text, then streams the raw
output. The app feeds both into its own libghostty-vt and draws from that. Keys
are encoded in the app, which has the terminal's modes, and sent as bytes; a
resize goes the other way and both sides reflow. The daemon answers a program's
queries, all but the clipboard's: `ClipboardRequested` goes to one client ahead
of the output that asks, and that client's terminal answers. Images go in that
output, and in no snapshot (Docs/design/terminals/images.md).

## Agent states

Docs/design/agents/ says what a user sees.

- **The daemon keeps each session's agent state**, Swift's SessionStates rules
  ported whole: reports, workers, program holds and pid sweeps land there, so a
  remote agent's dot is right while no app is connected. The app draws the
  summary it is sent and decides nothing about states.
- **A summary carries the detail a row draws**: the state's age, its note's
  message, the workers, the agent at the prompt, whether one is working and its
  conversation id. PROTOCOL_VERSION 5 added these and the events below.
- **News is an event of its own**, `SessionNews`, sent once as a change worth a
  banner lands and never in an attach's snapshot, so a reconnect posts no banner
  twice.
- **A report naming only a directory** marks the deepest watched worktree that
  holds it, sent as `WorktreeChanged` and `WorktreeNews` to each connection
  watching that worktree; a watch order that drops a worktree sends it clear.
  Reports that come while no connection watches, as before the app's first order
  or while a host is unreached, wait, up to 64, for the next order. The client
  keeps each worktree's state, so a late listener starts from it.
  `SetSeenWorktree` names the worktree a window shows while looked at, which
  clears such a Done as a pane's is, and is told again on each reconnect.
  `ClearWorktreeState` is the user's own clear of one, the worktree menu's Clear
  Status.
- **Pids are polled every 2 s while any is watched**, board or no board, since
  the daemon cannot know whether a board is open: one `kill(pid, 0)` a pid a
  tick.
- **Detection and Auto Rename run on the worktree's host**, in its login shell's
  environment, captured once per daemon with `HISTFILE=` empty and an 8 s bound.
  A run keeps 1 MiB of each stream and stops reading 250 ms after the agent
  exits, so a child left holding its output holds no reader. The prompt is one
  argument, which Linux caps at 128 KiB: the diff is cut at Swift's 20,000 bytes
  and each commit subject at 300.

## Remote hosts

Docs/design/remote-hosts.md says what a user sees.

- **Connecting**: `ssh -T -o BatchMode=yes … -- <host> <build> daemon --stdio`,
  through the user's ssh config, agent and keys, with `ssh` from the app's PATH
  (`/usr/bin/ssh` where none is). Multishell holds no credentials, and BatchMode
  refuses a password prompt that no terminal could answer. Keepalives of 15 s,
  three missed, notice a dead link in under a minute.
- **Each build is its own install**: `~/.multishell-server/<id>/multishell`,
  where `<id>` is the first 16 hex digits of the SHA-256 of the build's bytes. A
  probe over ssh prints `uname -s`, `uname -m` and the ids installed; a missing
  id is copied over the same ssh into a 0700 folder as `.partial` and renamed in
  whole. A rebuild is a new id, so a host never runs a build other than the
  app's. A daemon removes other ids unused for a month as it starts.
- **Which build**: `multishell-<os>-<arch>` (Rust's names, `linux-aarch64`),
  else the app's own helper for a host of this machine's OS and architecture. A
  host with neither is unreachable, saying which system it lacks.
  build/helper-builds.md says which an app carries and where.
- **Lasting**: `daemon --stdio` relays its pipes to `daemon.sock` in the build's
  folder, starting `multishell daemon` in a session of its own where none
  listens, logging to `daemon.log` there. Sessions outlive a dropped connection;
  the app reconnects at once, then after 1 s doubling to 30 s, and each pane
  reattaches to its session and redraws from its snapshot. The relay writes a
  marker first, so a startup file's output is skipped.
- **Ending**: the host's daemon ends 10 minutes after the last app leaves and
  the last shell exits, or on a `ShutDown`. The app never sends a remote host
  `ShutDown`, and a pane closed by a quit leaves its remote shell running. A
  host no project names, no add is under way on and no close waits for is let go
  of (2 s after a project stops naming it), so its ssh hangs up and its daemon
  can reach that exit.
- **Away**: a pane closed while its host is away has its session closed when the
  host is back. An open cut off by a drop is made again then; the daemon hands
  back the pane's session if it got that far. Session ids start at random in
  each daemon, so a pane holding one from a daemon since restarted finds none.
  Git state that comes before the app listens waits for it, up to 4096.
- **A connection that takes nothing for 30 s ends**, on a host's daemon: a
  half-open ssh link would otherwise hold each session it attached, and every
  other app's attach to them, once its queue filled.
- **Shell startup files and Ghostty's terminfo** sit in `shell-integration/` in
  the build's folder, so a pane on a host needs no entry installed there.
- **The helper on a host** reaches that host's daemon at its usual socket, so
  `multishell projects add` run there adds the project on that host, and hooks
  report as they do locally. A second app's daemon of the same build on that
  host would find the socket taken and serve shells without it.
- **Projects** carry a host (`host`, from step 5); none is this machine, so a
  Swift-written state file loads unchanged. A project's id is its path alone, so
  one path is a project on one host only; adding it on a second is refused.
- **Per host**: the app sends each host's daemon a `WatchGit` order of that
  host's projects, so a remote project is checked for missing like a local one,
  and routes each worktree request to the project's host.

## Safety

- No daemon listens on TCP. Remote access is ssh's to grant, as that user.
- Each host's socket sits in a folder only its user can enter.
- Opening a URL, a file in an editor or a notification always happens on the
  desktop, never on the host that asked.

## Checking

Local behaviour runs through the in-process daemon in every test, and a remote
host's through a stand-in `ssh`. build/helper-builds.md has the check over a
real sshd. Each step after Remote hosts is checked on a local project and on a
remote one.
