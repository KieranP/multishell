# The daemon on a remote host

docs/design/remote-hosts.md says what a user sees. Diagrams of connecting and of
a daemon's life are in docs/develop/data-flow.md.

- **Connecting**: `ssh -T -o BatchMode=yes … -- <host> <build> daemon --stdio`,
  through the user's ssh config, agent and keys, with `ssh` from the app's PATH
  (`/usr/bin/ssh` where none is). Multishell holds no credentials, and BatchMode
  refuses a password prompt that no terminal could answer.
- **What a slow connect is given**: a host that answers but whose login hangs is
  unreachable after 60 s for the probe, 30 s for the daemon's hello, or 3
  minutes in which a copy of the build does not move. A host let go of while
  connecting has its ssh hung up. Once connected, keepalives of 15 s, three
  missed, notice a dead link in under a minute.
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
  folder. Where none listens it starts `multishell daemon` in a session of its
  own, logging to `daemon.log` there. The relay writes a marker first, so a
  startup file's output is skipped.
- **The forwarded ssh agent**: sshd removes a connection's agent socket as the
  connection ends, and the daemon outlives it. So each relay points
  `ssh-agent.sock` in the build's folder at its own `SSH_AUTH_SOCK`, and the
  daemon it starts is given that link. With two apps connected the later one's
  agent answers. A daemon started by a connection with no agent has no link, so
  forwarding turned on later reaches only shells started once it has ended.
- **Reconnecting**: sessions outlive a dropped connection. The app connects
  again at once, then after 1 s doubling to 30 s, and each pane reattaches to
  its session and redraws from its snapshot. A connection that lasted under 10 s
  is waited after as a failed one is, or a daemon that crashes on each would be
  tried without end.
- **Ending**: the host's daemon ends 10 to 12 minutes after the last app leaves
  and the last shell exits, as it looks once a minute, or at once on a
  `ShutDown`. The app never sends a remote host `ShutDown`, and a pane closed by
  a quit leaves its remote shell running. The app lets go of a host that no
  project names, no add or removal is under way on and no close is owed, so its
  daemon can reach that exit. It does so 2 s after a project stops naming it, as
  a helper there has to hear the answer.
- **Closes are owed**: a session that leaves the store, however it does, adds
  its pane's id to `owedCloses` in the same save, and only the host's answer
  takes it off, as ssh can take 45 s to notice a dead link. They are sent on
  each connect and each change. A second copy of the app sends none.
- **What a close is owed for**: the pane's id does for a pane this run never
  opened, and a pane with no session is answered as closed. A shell that ended
  by itself is owed one too, since the daemon keeps its screen until then.
  Repair owes none for a tab it drops, which a newer build may still show.
- **A host owed a close that no project names** is connected once at launch and
  let go of when a try fails, the closes staying in the file.
- **An open cut off by a drop** is made again once the host is back, and the
  daemon hands back the pane's session if it got that far. A pane closed as its
  open is answered owes a close again, as the shell may have started after the
  first was sent.
- **Session ids start at random in each daemon**, so a pane holding one from a
  daemon since restarted finds none.
- **What the app misses while a host is away**: nothing is heard of files
  changed meanwhile, so the file tabs open from it are read again on each
  connection. Git state that comes before the app listens waits for it, up to
  4096 events.
- **A connection that takes nothing for 30 s ends**, on a host's daemon: a
  half-open ssh link would otherwise hold each session it attached, and every
  other app's attach to them, once its queue filled. What it was still to be
  told of worktrees' dots waits in a queue of its own, so no other app's dots
  wait on it.
- **An app that says nothing is pinged after 30 s and hung up on 2 minutes
  later**, by a host's daemon alone. A quiet link gone dead stays open to sshd
  for hours, and what its app had said it was looking at stood meanwhile: a Done
  on that pane never landed and a question for the clipboard had no answer. Any
  byte counts as an answer, and the 2 minutes start once the ping is written, as
  over a slow link it waits behind the 2 MB ssh holds. Cost: an app whose laptop
  slept longer than that connects again as it wakes.
- **Shell startup files and Ghostty's terminfo** sit in `shell-integration/` in
  the build's folder, so a pane on a host needs no entry installed there.
- **The helper on a host** reaches that host's daemon at its usual socket, so
  `multishell projects add` run there adds the project on that host, and hooks
  report as they do locally. A second app's daemon of the same build on that
  host would find the socket taken and serve shells without it.
- **Projects** carry a host (`host`), and none is this machine. A project's id
  is its path alone, so one path is a project on one host only; adding it on a
  second is refused. A worktree's id is its path alone too, so one at a path
  that a project on another host lists already gets no row: opened, it would
  show that host's shells, and its closes would be owed there.
- **Per host**: the app sends each host's daemon a `WatchGit` order of that
  host's projects, so a remote project is checked for missing like a local one,
  and routes each worktree request to the project's host.

## Safety

- No daemon listens on TCP. Remote access is ssh's to grant, as that user.
- Each host's socket sits in a folder only its user can enter.
- Multishell runs no `gh` or `circleci` on a host, so no login there is used and
  none here leaves this machine (services.md).
- Opening a URL, a file in an editor or a notification always happens on the
  desktop, never on the host that asked.
