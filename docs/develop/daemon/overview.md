# The daemon

Everything that touches a machine's files, processes and git runs in a daemon,
and the GPUI app is a client of one daemon per machine. On its own machine the
app runs the daemon inside its own process. Another machine runs it as
`multishell daemon`, reached over the user's own `ssh`, so a project there has
every feature a local one has.

## What runs where

| Daemon, one per host                                        | App, one per desktop                                     |
| ----------------------------------------------------------- | -------------------------------------------------------- |
| Ptys and shells, with a libghostty-vt per session for state | Rendering, input, the libghostty-vt each pane draws from |
| Session states, agent detection, reports, workers, hooks    | Windows, views, themes, settings, shortcuts              |
| Git reads, the watcher, paced reads, worktree create/remove | The workspace state file (projects, tabs, groups)        |
| File reads, the Files panel's lists, search, image bytes    | Notifications, the dock badge, opening URLs and editors  |
| Which repository a checkout is, for the reads beside it     | Pull requests and CI: every `gh` and `circleci`          |
| The helper's socket on that host                            | The daemons it connects to, each project's host          |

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
  The last client to ask for window requests gets them. With none connected, the
  helper is told so.

## The protocol

- **Frames**: a length, a kind, a body. Control bodies are JSON through serde,
  so a capture reads in a terminal; a pty's output travels as raw bodies tagged
  by its session, with no base64. A reply has no raw body, so a screenshot's PNG
  and an image tab's copies go base64 in their JSON, a third larger.
- **A body past 16 MiB goes in parts**: leading `Part` frames of 16 MiB, joined
  to the next frame, so a large window's screenshot reaches the helper. Past 256
  MiB a frame fails alone, as one JSON refuses does.
- **A body of 2 KB or more to an app across ssh is compressed**, by zlib at
  level 3, in a `Compressed` frame that names the kind it holds. One that would
  not shrink goes as it is. 64 KB of a coloured diff goes as 17 KB, for 0.35 ms
  on the host and 0.08 ms in the app; base64 loses the quarter it added. 2 KB
  takes 32 µs in all and saves 1.3 KB, 0.1 ms at 100 Mbit/s, and a shorter one
  would save less than a packet. What the app sends is short and goes as it is,
  and so does everything on this machine, where a copy costs less. The owner
  chose this over ssh's own `Compression=yes` (2026-12-24).
- **A body that expands past 256 MiB ends the connection**, a host not being
  trusted with how far its bytes expand.
- **Shape**: requests with ids and their replies; subscriptions that stream
  events (a session's state, a worktree's git status, a watched folder); and
  per-session byte streams in both directions.
- **One code path locally and remotely**: the in-process daemon talks the same
  frames over an in-memory duplex, so every local test runs the wire format.
- **Versioned**: the first frame on a connection names the protocol version, and
  a mismatch stops the handshake. A remote host never runs another build
  (remote-hosts.md), so a mismatch there means a stale socket, not a choice to
  offer. The daemon's hello carries its home, which a `~` worktree folder
  expands to.
- **Paths are bytes.** A path that is UTF-8 goes as a JSON string, any other as
  `{"bytes":[…]}` (core's `wire_path.rs`). A value JSON refuses fails its own
  request with `Unencodable`, never the process or the connection. Git's paths,
  its arguments, a hook's `cd` and a Trash entry's name are bytes too. The state
  file keys a worktree's port, tabs and name by its path as JSON text, so a
  worktree git lists at a folder that is not UTF-8 is left out of the sidebar
  rather than failing every save.

## Worktrees

- **Every request that runs git or a hook runs off the connection's read loop**,
  so a slow one never holds up a pty. `StopOperation` does not, as it ends one.
  `protocol/requests/` has them all, each with the type of its reply.
- **`JudgeRemoval` goes before the pre-delete hook**: refused over work held
  there, or told another directory took the path, where no hook runs.
- **The branch goes last, in its own request**, after the post-delete hook,
  which may want to push it. One request for the lot would delete it first.
  `RemoveBranch` keeps a branch the project's checkout is on and the one origin
  names as its default, and a detached checkout keeps none. A refusal carries
  the branch's tip; Force Deletion forces only while it is still there.
- **A refused or stopped add deletes a branch it made**, unless git lists the
  worktree. A stopped one also force-removes the worktree git had begun, and the
  folders it made that are empty. A worktree listed before git ran, or on
  another branch, is never taken as this add's, so adding one twice is refused.
- **Hooks** run through the host's login shell, with `MULTISHELL_PROJECT_PATH`,
  `_PROJECT_NAME`, `_WORKTREE_PATH`, `_BRANCH` and `_PORT` (unset before a
  worktree has a block). A timeout hangs up on the hook's group, then kills it 3
  s later; Cancel stops it the same way.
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
- **What it sends is under `Event::GitState`**: `Status` as a row's counts
  change, `Branches` (the default branch and each branch's last commit),
  `Merges`, `ProjectPresence`, and the events below.
- **`WorktreesChanged`** has the app list the project again, after a checkout or
  a worktree made outside it.
- **`FilesChanged`** names the paths a batch touched in a worktree, or none for
  a git change, so a file tab re-reads on an edit that left the counts alone. It
  goes out even where the app is behind another or git ignores the path.
- **`SharedSettings`** carries a project's `.multishell.json`, checked by date
  and size on each batch and tick, whatever is in front.
- **`ServiceBranches`** carries what the app's reads of pull requests and runs
  need of each scan (services.md).
- **`ReadSharedSettings`** reads and confines that file now, watched or not, for
  a create or a removal about to use it. **`WriteSharedSettings`** replaces it
  whole for Export, answering with it as read back.
- **`ReadStatus`** reads one worktree now, past the pace and in the background,
  for `worktrees show`. `None` where git failed or the connection has no watch.
- **The watcher is the `notify` crate**: FSEvents on macOS, inotify on Linux. It
  is armed on a thread of its own, as inotify walks every folder of a recursive
  watch and a stalled mount would hold up a runtime thread. git runs with
  `column.ui`, `log.showSignature` and `status.showUntrackedFiles` forced
  through `GIT_CONFIG_COUNT`, as merged-branch.md says.

## The Files panel

Each runs off the read loop.

- **`ListFiles`** answers a worktree's paths, ignored entries, changes and
  counts in one reply, so the tree and its footer come from one read. The order
  carries the base (`HEAD` or a branch), the counting setting and whether to
  list ignored entries; `NoGit` where the host has no git.
- **`ReadFolder`** lists an ignored folder's entries from disk, a link counting
  as a folder only where it leads to one inside the worktree. Where the folder
  asked for is reached through a link, it answers the folder's own path too, by
  which the watcher tells its changes.
- **`SearchText`** runs `git grep` and sends each batch of files it prints as a
  `TextFound` event under the request's id, then answers with whether the list
  was cut, or git's refusal; a `StopOperation` with its id ends git and answers
  `Stopped`. docs/design/files/project-search.md says why each part went its
  way.

## File tabs

Each runs off the read loop.

- **`OpenFile`** answers what a click opens a worktree's file as: `Text` or
  `Image` at the path its links lead to, `DefaultApplication` for a PDF, or
  `Refused` for a file that is no text, gone with no copy in git, or behind a
  link leading out.
- **A request that may answer an image says which system's app asks**
  (`DrawnImages`), as a Mac draws formats a Linux app cannot, from a Linux host
  too.
- **`ReadFile`** answers the file on disk against its committed side. The order
  carries the base (`HEAD` or a branch) and the diff algorithm. The answer is
  rows with their numbers and staged marks, an image's bytes with its committed
  copy's, or a notice (`Binary`, `Missing`, `TooLarge`, `Unreadable`). It also
  says whether the file is gone and what the change did to it.
  docs/design/files/file-tabs.md and image-tabs.md say why each part.

## Agent hooks

Each runs off the read loop.

- **`ReadAgentHooks`** answers each agent's hook file and whether ours are in
  it, current or an older build's, found in the login shell's environment, as
  the agents find them. `ChangeAgentHooks` installs or removes one agent's and
  answers the same list, or a refusal the app words, naming the file.
- **Each file carries what an install writes**, for Settings' Show to display
  and copy. The host makes it, as it names that host's helper link.

## Folders, links and editors

- **`HasFolder`** says whether anything is at a worktree's path, starting no
  git, before the app shows it.
- **`OpenLink`** judges a path or `file:` URL clicked in a pane on the pane's
  host: a text file with its line and column, what a default app may open, or a
  refusal. docs/design/terminals/links.md has the rule.
- **`FindEditors`** answers the catalogue editors whose command is on the login
  shell's PATH. The app adds the applications Launch Services knows by bundle
  id, a lookup the daemon, with no AppKit, cannot make.
- **`AskLoginShellAgain`** runs the host's login shell afresh and answers once
  it has, so the finds sent after it look on the PATH it gives, and the asking
  connection's watch looks for git again. The app sends it on a Refresh. A
  daemon under test answers without starting the shell.
- **`RunEditor`** runs an editor's own command on a worktree or a file, at a
  line and column where one is given, through the project's shell, and answers
  as it ends, which may be as the editor closes. The app asks only this
  machine's daemon.

## Terminals across the wire

The daemon keeps each session's libghostty-vt as the truth: it sees OSC 133
marks, OSC 7501 program status, titles and bells where they happen, so state
dots and agent states come from the host whatever the app is doing. On attach it
sends libghostty's binary snapshot of the terminal, then streams the raw output
(docs/design/terminals/reattaching.md). The app makes its own libghostty-vt from
the first, feeds it the second and draws from that. Keys are encoded in the app,
which has the terminal's modes, and sent as bytes; a resize goes the other way
and both sides reflow. The daemon answers a program's queries, all but the
clipboard's: `ClipboardRequested` goes to one client ahead of the output that
asks, and that client's terminal answers. An image's pixels go in that output,
and in no snapshot (docs/design/terminals/images.md).

## Agent states

docs/design/agents/ says what a user sees.

- **The daemon keeps each session's agent state**: reports, workers, program
  holds and pid sweeps land there, so a remote agent's dot is right while no app
  is connected. The app draws the summary it is sent and decides nothing about
  states.
- **A summary carries the detail a row draws**: the state's age, its note's
  message, the workers, the agent at the prompt, whether one is working and its
  conversation id.
- **News is an event of its own**, `SessionNews`, sent once as a change worth a
  banner lands and never in an attach's snapshot, so a reconnect posts no banner
  twice.
- **A report naming only a directory** marks the deepest watched worktree that
  holds it, sent as `WorktreeChanged` and `WorktreeNews` to each connection
  watching that worktree. A watch order that drops a worktree sends it clear.
- **Such a report waits where no connection watches**, as before the app's first
  order or while a host is unreached: up to 64, for the next order.
- **The daemon keeps worktree states as its last app goes**, and tells the next.
  The app drops those a connection told of as that connection ends, or one that
  cleared meanwhile would stay.
- **`SetSeenWorktree` names the worktree a window shows while looked at**, which
  clears such a Done as looking at a pane clears its own. It is told again on
  each reconnect. `ClearWorktreeState` is the worktree menu's Clear Status.
- **Pids are polled every 2 s while any is watched**, board or no board, since
  the daemon cannot know whether a board is open: one `kill(pid, 0)` a pid a
  tick.
- **Detection and Auto Rename run on the worktree's host**, in its login shell's
  environment, captured once per daemon with `HISTFILE=` empty and an 8 s bound.
- **An Auto Rename run keeps 1 MiB of each stream**, and drops what comes more
  than 250 ms after the agent exits. A child left holding the pipes still has
  them read until it ends, or it would die of SIGPIPE at its next line.
- **Its prompt is one argument, which Linux caps at 128 KiB**, so the diff is
  cut at 20,000 bytes and each commit subject at 300.

## Checking

Local behaviour runs through the in-process daemon in every test, and a remote
host's through a stand-in `ssh`. build/helper-builds.md has the check over a
real sshd. What reaches a host is checked on a local project and on a remote
one.
