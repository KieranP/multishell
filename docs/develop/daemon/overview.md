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

- **Agent status.** An agent's hooks run on its own host and report to that
  host's daemon, so its state is right while no app is connected.
- **Git state.** The daemon watches the worktrees the app names, paced as
  design/worktrees/watching-and-status-reads.md says. git runs with the
  repository-locating variables cleared and its messages in English, so the
  app's environment never redirects it and its output parses.
- **Requests only a window answers**, such as `ui show`, go from the host's
  daemon to the last client that asked for them (helper.md).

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
- **One code path locally and remotely**: the in-process daemon talks the same
  frames over an in-memory duplex, so every local test runs the wire format.
- **Versioned**: the first frame on a connection names the protocol version, and
  a mismatch stops the handshake. An app only connects to its own build on a
  host (remote-hosts.md), so a mismatch there means a stale socket, not a choice
  to offer. Two builds' daemons go by a version of their own for what they say
  of sessions (other-builds.md). The daemon's hello carries its home, which a
  `~` worktree folder expands to.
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
- **A hook's timeout hangs up on its group, then kills it 3 s later**, so it has
  time to clean up. Cancel stops it the same way.
- **The Trash**: macOS moves a removed worktree with `NSFileManager`, which uses
  the account's Trash whatever `HOME` says. Linux moves it to the freedesktop
  home trash. A volume with no Trash, or the setting off, deletes outright.

## Git state

- **`WatchGit` carries the whole order each time**, not a change, so the daemon
  never holds a list that drifted from the app's.
- **`FilesChanged` goes out for an edit that left the counts alone**, so a file
  tab re-reads. It goes even where the app is behind another or git ignores the
  path.
- **`ReadSharedSettings` reads and confines `.multishell.json` now**, watched or
  not, since a create or a removal is about to use it.
- **The watcher is armed on a thread of its own**, as inotify walks every folder
  of a recursive watch and a stalled mount would hold up a runtime thread.
  dependencies.md says why macOS and Linux have a watcher each.

## Files, links and editors

- **`ListFiles` answers paths, changes and counts in one reply**, so the tree
  and its footer come from one read.
- **`ReadFolder` counts a link as a folder only where it leads to one inside the
  worktree.** Where the folder asked for is reached through a link, it answers
  the folder's own path too, by which the watcher tells its changes.
- **`SearchText` sends each batch of files as it is found**, so rows show while
  `git grep` runs. docs/design/files/project-search.md says why.
- **A request that may answer an image says which system's app asks**
  (`DrawnImages`), as a Mac draws formats a Linux app cannot, from a Linux host
  too.
- **`ReadAgentHooks` carries what an install writes**, for Settings' Show. The
  host makes it, as it names that host's helper link and finds each file in its
  own login shell's environment, as the agents do.
- **`OpenLink` judges a click on the pane's host**, where the file is.
  docs/design/terminals/links.md has the rule.
- **`FindEditors` answers only the editors with a command on the PATH.** The app
  adds the applications Launch Services knows by bundle id, a lookup the daemon,
  with no AppKit, cannot make.
- **`AskLoginShellAgain` answers once the shell has run**, so the finds sent
  after it look on the PATH it gives. The app sends it on a Refresh.

## Terminals across the wire

The daemon keeps each session's libghostty-vt as the truth: it sees OSC 133
marks, OSC 7501 program status, titles and bells where they happen, so state
dots and agent states come from the host whatever the app is doing. The app's
copy is made from libghostty's binary snapshot, then fed the raw output
(docs/design/terminals/reattaching.md). Keys are encoded in the app, which has
the terminal's modes. The daemon answers a program's queries, all but the
clipboard's, which only the app can read. An image's pixels go in the output,
and the newest images' in a snapshot too (docs/design/terminals/reattaching.md).

## Agent states

docs/design/agents/ says what a user sees.

- **The daemon keeps each session's agent state**: reports, workers, program
  holds and pid sweeps land there, so a remote agent's dot is right while no app
  is connected.
- **News is an event of its own**, `SessionNews`, sent once as a change worth a
  banner lands and never in an attach's snapshot, so a reconnect posts no banner
  twice.
- **A report naming only a directory** marks the deepest watched worktree that
  holds it, and waits for the next watch order where no connection watches, as
  before the app's first or while a host is unreached.
- **The daemon keeps worktree states as its last app goes**, and tells the next.
  The app drops those a connection told of as that connection ends, or one that
  cleared meanwhile would stay.
- **`SetSeenWorktree` names the worktree a window shows while looked at**, which
  clears such a Done as looking at a pane clears its own.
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
