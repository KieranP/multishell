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
  git says of them, paced as design/worktrees/watching-and-status-reads.md
  says. The app never watches a remote folder, and reads it only by asking.
- **Git for a folder.** Adding a project asks the daemon what a folder is:
  gone, no repository, or a repository and its main worktree. The daemon runs
  git with the repository-locating variables and the locale cleared, so the
  app's environment never redirects it and its output parses in English.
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
  so a capture reads in a terminal; a pty's output and a file's bytes travel as
  raw bodies tagged by their session or request, with no base64.
- **Shape**: requests with ids and their replies; subscriptions that stream
  events (a session's state, a worktree's git status, a watched folder); and
  per-session byte streams in both directions.
- **One code path locally and remotely**: the in-process daemon talks the same
  frames over an in-memory duplex, so every local test runs the wire format.
- **Versioned**: the first frame on a connection names the protocol and daemon
  versions. A mismatch on a remote host offers to install the matching daemon.

## Worktrees

- **Requests**: `ListWorktrees`, `BlockingBranch`, `AddWorktree`,
  `RemoveWorktree`, `RemoveBranch`, `RemovalFacts`, `RunHook` and
  `StopOperation`. All but the last run off the connection's read loop, so a
  slow git or a hook never holds up a pty.
- **The branch goes last, in its own request.** Swift deleted it after the
  post-delete hook; one removal request would have run it before.
  `RemoveBranch` keeps a branch the project's checkout is on and the one
  origin names as its default, and a detached checkout keeps none. A refusal
  carries the branch's tip; Force Deletion forces only while it is still there.
- **A refused or stopped add puts back what it made**: the folders it created
  and a branch it made, unless git lists the worktree. A stopped one also
  force-removes the worktree git had begun. A worktree listed before git ran
  is never taken as this add's, so adding one twice is refused.
- **Hooks** run through the host's login shell, as Swift's did, with
  `MULTISHELL_PROJECT_PATH`, `_PROJECT_NAME`, `_WORKTREE_PATH`, `_BRANCH` and
  `_PORT` (unset before a worktree has a block). A timeout hangs up on the
  hook's group, then kills it 3 s later; Cancel stops it the same way.
- **The Trash**: macOS moves a removed worktree with `NSFileManager`
  (`objc2-foundation`), which uses the account's Trash whatever `HOME` says.
  Linux moves it to the freedesktop home trash. A volume with no Trash, or
  the setting off, deletes outright.

## Git state

- **`WatchGit`** carries the whole order each time: the host's projects, their
  worktrees with branch and whether each is wanted, the counting setting and
  whether a window is in front. A whole order rather than changes, so the
  daemon never holds a list that drifted from the app's.
- **One watch per connection**, made by its first `WatchGit` and ended with the
  connection.
- **Events**, under `Event::GitState`: `Status` when a row's counts change,
  `Branches` (the resolved default branch and each branch's last commit),
  `Merges`, `ProjectPresence` and `WorktreesChanged`, the last for the app to
  list the project again after a checkout or a worktree made outside it.
- **`ReadStatus`** reads one worktree now, past the pace and in the background,
  for `worktrees show`. `None` where git failed or the connection has no watch.
- **The watcher is the `notify` crate**: FSEvents on macOS, inotify on Linux.
  git runs with `column.ui`, `log.showSignature` and `status.showUntrackedFiles`
  forced through `GIT_CONFIG_COUNT`, as merged-branch.md says.

## Terminals across the wire

The daemon keeps each session's libghostty-vt as the truth: it sees OSC 133
marks, OSC 7501 program status, titles and bells where they happen, so state
dots and agent states come from the host whatever the app is doing. On attach it
sends a snapshot of the screen and scrollback as VT text, then streams the raw
output. The app feeds both into its own libghostty-vt and draws from that. Keys
are encoded in the app, which has the terminal's modes, and sent as bytes; a
resize goes the other way and both sides reflow.

## Remote hosts

- **Connecting**: `ssh -T <destination> multishell daemon --stdio`, through the
  user's ssh config, agent and keys. Multishell holds no credentials.
- **Lasting**: `--stdio` connects to the host's long-lived daemon over its
  socket, starting it if none runs. Sessions outlive a dropped connection or a
  closed app, and the app reattaches on reconnect. The in-process local daemon
  ends with the app, as the Swift app's sessions did.
- **Installing**: when `multishell` is missing or the wrong version, the app
  copies the build for that host's OS and architecture over the same ssh, to a
  versioned path under the user's home, as editors' remote servers do.
- **Projects** gain a host (`host`, from step 5). A Swift-written state file
  has none, which reads as this machine, so it loads unchanged. Until step 8
  a project with a host is never checked for missing.

## Safety

- No daemon listens on TCP. Remote access is ssh's to grant, as that user.
- Each host's socket sits in a folder only its user can enter.
- Opening a URL, a file in an editor or a notification always happens on the
  desktop, never on the host that asked.

## Checking

Local behaviour runs through the in-process daemon in every test. The Linux
container doubles as a remote host: it runs sshd, and integration tests connect
to it from macOS and from a second container. Each step after Remote hosts is
checked on a local project and on a remote one.
