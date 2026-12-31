# State on disk

One folder holds everything the app keeps:
`~/Library/Application Support/Multishell` on macOS, and
`$XDG_DATA_HOME/multishell` on Linux, `~/.local/share/multishell` where that is
unset. `StatePaths` in the daemon names each file. A remote host has the same
folder for its daemon's socket, links, shell scripts and drops, but no state
file.

## Builds

- **A debug build keeps its own of everything but the themes**, its variant in
  each name: `state.debug.json`, `multishell.debug.sock`, `bin.debug/`. So a
  debug run never touches what the installed app saved.
- **A debug bundle made in a git worktree adds that worktree's name**, so two
  can run at once. The bundling script compiles the name into the app and its
  helper, since `open` passes no environment to what it launches.
- **A long name is cut, and ends in a hash of the whole**, so the socket under a
  home of usual length needs no short path (see below). `feature-auth-login` and
  `feature-auth-logout` so keep their own files.
- **Settings prints the state file**, and `multishell info` the state file and
  socket of the copy that answered, so nobody has to work out a variant.

## What is saved

- **`state.json`** holds the workspace and every setting, and under `shortcuts`
  only the commands whose keys the user changed (design/shortcuts.md).
- **Not in it, as it lasts only for the run**: processes, shell titles, a
  branch's last commit, filters, what is expanded or collapsed beyond a
  project's chevron, a file tab's text, the pull requests and CI runs last read,
  the quick switcher's recent worktrees, whether the Agents Dashboard is up, and
  everything of the debug tools, which start off at every launch.
- **A file that will not read is moved aside** as `state.<time>.broken.json`
  (design/state-and-store.md).
- **`panel-widths.json` and `window-frame.json` are about this screen**, so they
  are not in the state file. A debug build starts at the first widths, and
  resizing it never moves the installed app's. Widths set in 2026.12.22 or
  before, kept in the system's preferences, are not carried over: both panels
  start at their first widths once, an acceptable loss.
- **`reviews/` holds a file per worktree of its review comments**, named by a
  digest of the worktree's path, which may be longer than a file name may be. It
  goes with the worktree (design/files/review-comments.md).
- **Themes are JSON in `themes/`**, shared by every build. The `examples` folder
  inside it is not loaded: it holds copies of the built-in themes, written when
  the user opens the folder, over any that differ. An
  `example.multishell.dark.json` or `.light.json` in `themes/` itself has no
  sections and would be alerted about as broken, so a launch deletes it.
- **`drops/` holds images pasted from the clipboard and the notes sent to an
  agent**, swept at launch once a week old. A note for an agent on another host
  is in that host's own, swept before each note is written.

## How a file is written

- **Whole or not at all**, and 0666 less the umask rather than a temporary
  file's 0600, so a `.multishell.json` in a repository reads for others. A file
  already there keeps its own mode.
- **JSON is written by an encoder of ours**, `shared/json.rs` in core: keys
  sorted, `" : "` between key and value, and numbers spelled one way. Files
  already committed and saved are in that form, so one saves back byte for byte
  and a `.multishell.json` diffs cleanly. An enum case with an unlabelled value
  is `{"case":{"_0":…}}`, in files and on the socket.

## The socket

- **It is mode 0600**, bound under a staging name and renamed into place, so it
  is never briefly world-readable: the mode comes from the umask at bind, and
  umask is process-wide. That mode is all that stops another account running a
  command in a pane (design/agents/command-line.md).
- **A path longer than `sun_path` is reached by a short one.** That holds 103
  bytes on macOS and 107 on Linux, but limits only the string the kernel is
  handed, not where it leads. So a private folder with a random name is made in
  `/tmp`, holding a link to the socket's own folder. The bind or connect goes
  through the link, and the folder is removed at once. It is not in `TMPDIR`,
  which takes about 50 bytes on a Mac.
- **The socket's file name still has to fit** beside that folder's, and `/tmp`
  has to take one. A refusal then names the socket, the staging file being no
  concern of the user's.
- **A lock file beside it is never removed**: unlinked at quit, a launch that
  opened it just before would lock the orphan while the next made a fresh one,
  and both would own the socket.
- **The lock tells a second launch the socket has a live owner.** A connect
  alone cannot: a listener whose accept backlog is full refuses one exactly as a
  dead socket does.
- **It is a record lock, not `flock`**: a child forked while an `flock` is held
  keeps it until it execs, and this process spawns freely.
- **Every socket descriptor closes at exec.** A shell started while a reply was
  pending held the connection open, and the helper waited on its end for as long
  as that shell lived.

## Links and generated files

- **`bin/multishell` is a link to the running daemon's own helper**, pointed
  there as it starts. Hook lines and `/usr/local/bin/multishell` both name the
  link, so moving the app breaks neither. Each build has its own, so a debug
  launch never takes the installed app's hooks.
- **`cli/multishell` is kept pointed the same way**, since a
  `/usr/local/bin/multishell` already installed may name it.
- **`/usr/local/bin/multishell` is made only when the user installs the tool**,
  through an administrator prompt. Another build's link counts as installed, so
  two builds do not take it from each other, and a file of the user's own is
  left alone (design/settings/window-and-pages.md).
- **`shell-integration/` is written at launch** from files compiled into the
  daemon, so an edit there lasts until the next one. It holds the shells'
  startup files and Ghostty's terminfo entry, in a folder only the user can
  enter. They are not flushed to the disk, as a file a power cut left short is
  written again at the next launch.
- **It stays after a quit and is not in a temporary folder.** macOS deletes what
  lies in those unread for three days, which took the files from under an open
  app's panes, and a tmux server started in a pane outlives the app.
- **Only a file that differs is written**, and one this build does not have is
  removed: a second copy of the build emptied the folder under the first's
  shells, and an older build's `.zlogin` would still be read.
- **On Linux a page opened in the browser is written in the Downloads folder**,
  in a hidden folder each build has its own of, gone at quit
  (design/files/rendered-tabs.md).

## Files that are someone else's

- **Agent hooks are written only when asked**, each in that agent's own config
  directory. A launch leaves alone even one an older build wrote
  (design/agents/hook-files.md). A file the user shares keeps a copy as it was
  the first time, `.before-multishell` beside it. A file of ours alone is
  deleted to remove.
- **Those directories are under `$HOME`**, as the agents read it, and under the
  account's home only where `HOME` is unset or empty: the account's home alone
  sent a test's helper into the developer's own files. Claude's moves to
  `CLAUDE_CONFIG_DIR` and Gemini's home to `GEMINI_CLI_HOME` where the login
  shell sets them.
- **The user's Ghostty config is read and never written**
  (design/terminals/engine-and-config.md).
- **`multishell debug screenshot` writes its PNG from the helper**, to the file
  named or a new one under `/tmp`, so the app writes to no path a request names.
- **A repository may carry `.multishell.json` at its root**, written by Export,
  with a project's settings less what is the user's own: the agent and its
  flags, whether conflicts go to it, the shell, the integrations, the actions'
  keys and the trust answers. What it said is never saved in the state file,
  where a restored copy would trust a file nobody looked at.
- **A host reached over ssh has `~/.multishell-server/`** for the helpers copied
  to it, a folder a build (daemon/remote-hosts.md).
