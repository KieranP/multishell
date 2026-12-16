# State on disk

Under `~/Library/Application Support/Multishell`.

- **A debug build keeps its own state file, socket, integration, drops and
  reviews directories, and its own helper link**; themes and the hooks' helper
  link are shared.
- **A debug build made in a git worktree adds that worktree's name**, so two can
  run at once. The bundling script compiles the name into the app and its
  helper, `open` passing no environment to what it launches.
- **The name is cut short and spelled conservatively**, a socket path having
  only `sun_path` to fit in, some of it taken by the staging suffix. A name cut
  or respelled ends in a hash of the whole, so `feature-auth-login` and
  `feature-auth-logout` keep their own files. A state file from before the hash,
  under the plain cut name, is moved to the new one at launch where nothing is
  there yet. Cost: two worktrees that shared the cut name shared one file, which
  the first to launch takes.
- **Settings prints the state file**, and `multishell info` the state file and
  socket of the copy that answered.
- **`state.json`** holds the workspace and every setting, and under `shortcuts`
  only the commands whose keys the user changed (design/shortcuts.md).
- **Not in it**: processes, shell titles, the shell a tab resolved to, a
  branch's last commit time, the sidebar filter or a project collapsed under it,
  which Hidden sections are expanded, a file tab's text, the All changes tab's
  collapsed files and opened folds, the Files panel's filter and the folders
  opened in it, the pull requests and CI runs last read, which of their checks,
  threads and failures were picked or sent to an agent, the quick switcher's
  recent worktrees, whether the Agents Dashboard is up, or anything about the
  debug tools. Those are runtime state, so the debug tools start off at every
  launch and write nothing to disk or defaults.
- **Files from before groups and before file tabs are repaired on load**
  (design/tabs-and-groups/groups-and-dragging.md, design/files/file-tabs.md), an
  agent id the catalogue retired is forgotten, and a broken file is moved aside
  with a timestamp (design/state-and-store.md).
- **Themes are JSON in a themes folder**, with the examples in an `examples`
  folder inside it, written when the user opens the folder and not loaded. Each
  is a copy of a built-in theme, and one that differs is rewritten then.
- **The socket is mode 0600**, bound under a staging name and renamed into
  place, so it is never briefly world-readable: the mode comes from the umask at
  bind, and umask is process-wide. The command line's requests come in on it
  too, so that mode is all that stops another account running a command in a
  pane (design/agents/command-line.md).
- **So the longest path that binds is two bytes shorter than `sun_path`
  allows**, the `.b` of the staging name, and the refusal names the socket
  rather than the staging file, which is no concern of the user's.
- **A lock file beside it is never removed**: unlinked at quit, a launch that
  opened it just before would lock the orphan while the next made a fresh one,
  and both would own the socket. A running instance holds an exclusive record
  lock on it while it listens, which tells a second launch the socket has a live
  owner (design/state-and-store.md).
- **A record lock, not `flock`**: a child forked while one is held keeps it
  until it execs, and this process spawns freely.
- **A connect alone cannot tell**: a listener whose accept backlog is full
  refuses one exactly as a dead socket does.
- **Every socket descriptor closes at exec**: libghostty forks a pane's shell
  without closing what it inherits. A shell started while a reply was pending
  held the connection open, and the helper waited on EOF for as long as that
  shell lived.
- **Symlinks to the helper are pointed at the launching build's at launch**: the
  shared one in `bin/`, which hook lines reference through the home directory,
  and the build's own in `cli/`.
- **`/usr/local/bin/multishell` is a link to the build's own link**, `cli/`
  beside `bin/` with the variant in its name, made only when the user installs
  the tool, through an administrator prompt. It once named the shared link, so
  after a debug launch the installed tool drove the debug app; an install still
  naming it, or a link left dangling, reads as not installed, and Settings
  offers it again. Another build's link or a file of the user's own counts as
  installed, so two builds do not take it from each other.
- **`shell-integration/` is written at launch** from files compiled into the
  app, so an edit there lasts until the next one. It holds the shells' startup
  files, Ghostty's terminfo entry and the files Ghostty's own integration would
  be sourced from.
- **It stays after a quit and is not in a temporary folder.** macOS deletes what
  lies in those unread for three days, which took the files from under an open
  app's panes, and a tmux server started in a pane outlives the app.
- **Only a file that differs is written**, and one this build does not have is
  removed: a second copy of the build emptied the folder under the first's
  shells, and an older build's `.zlogin` would still be read.
- **The drops directory holds images pasted from the clipboard and the notes
  sent to an agent**, swept at launch once a week old. A note for an agent on
  another host is in that host's own, swept before each note is written.
- **On Linux a page opened in the browser is written in the Downloads folder**,
  in a hidden folder each build has its own of, gone at quit
  (design/files/rendered-tabs.md).
- **The reviews directory holds a file per worktree of its review comments**,
  named by a digest of the worktree's path, removed with the worktree. Not in
  `state.json` (design/files/review-comments.md).
- **The merged Ghostty config passes through the temporary directory**, a file
  per load, gone once libghostty has read it
  (design/terminals/engine-and-config.md).
- **`multishell debug screenshot` writes its PNG from the helper**, to the file
  named or a new one under `/tmp`, so the app writes to no path a request names.
- **libghostty is built without its crash reporter**, so it keeps no crash
  directory, and it never opens the user's Ghostty config, which the app reads
  and never writes.
- **Agent hooks are written only when asked**, each in that agent's own config
  directory; launch leaves alone even one an older build wrote
  (design/agents/reports-and-hooks.md). Four of them keep a copy of the file as
  it was the first time, beside it; the other two are files of ours alone and
  are deleted to remove.
- **Those directories are under `$HOME`**, as the agents read it, and under the
  account's home only where `HOME` is unset or empty: the account's home alone
  sent a test's helper into the developer's own files. Claude's moves to
  `CLAUDE_CONFIG_DIR` and Gemini's home to `GEMINI_CLI_HOME` where the login
  shell sets them.
- **Gemini's own settings are read where Gemini reads them**
  (design/agents/background-work.md); the hook file does not follow them to the
  temporary directory under an empty `HOME`.
- **The sidebar's and the Files panel's widths live in user defaults**: a
  release's in the `io.multishell.app` domain, a debug build's in one named for
  its variant, so `window sidebar-width` on a scratch run never moves the
  installed app's. Cost: a debug build starts at the initial widths.
- **A repository may carry `.multishell.json` at its root**, written by Export,
  with a project's settings less the agent, its flags, whether conflicts go to
  it, the shell, the integrations, the actions' keys and the trust answers. What
  it said is never saved in the state file, where a restored copy would trust a
  file nobody looked at.
- **Decide what a blank one means.** Coerce to "none" where that and "no
  opinion" agree, and leave it alone where blank is how "none" is spelled. Left
  uncoerced, a blank hook counts as a hook, and the trust question asks about an
  empty script.
