# The daemon on a remote host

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
