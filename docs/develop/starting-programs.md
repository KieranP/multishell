# Starting programs and waiting for them

How a program is started, given a terminal and reaped. Which crate does it is in
layout.md.

## Sessions and groups

- **A program whose exit is awaited starts through `tokio::process`.**
  `pty-process` gives a session's program its own session with the replica as
  controlling terminal (setsid and `TIOCSCTTY` between fork and exec, no
  allocation), and `process-wrap` gives every other program a process group of
  its own, so a stop reaches what it started too.
- **std starts the rest**: a host's daemon, whose starter has no runtime and
  exits first, and the short blocking runs of the platform crate and the helper.
- **A start of another app outside `multishell-subprocess` takes out
  `inherited_shell_state()` itself**, as the platform crate's do. An editor
  given it passes it on, and an agent run there reports to the pane this app was
  launched from (design/terminals/sessions.md). The helper's `open` leaves it
  in, as the app takes it out of its own starts.
- **std resets only the signal mask and SIGPIPE in the child**, so a hang-up,
  interrupt or quit this process was started ignoring, as under `nohup`, would
  be ignored in every pane. An exec puts a signal with a handler back to its
  default, so before the first pane each ignored one gets a handler that does
  nothing, and this process goes on as if it ignored it. Which are ignored is
  read from `/proc` or a Mac's process table, as no safe call says. The others
  are left alone, or an interrupt would no longer end this process.
- **Any other program gets a session only where this process has a terminal**: a
  group would let it prompt on `/dev/tty`, or stop as it tries to. An app opened
  from the Dock has none, nor does a host's daemon.

## Forking on macOS

- **std starts a session with a fork, and all else with `posix_spawn`.** A spawn
  takes about 0.15 ms and a fork 0.8 ms.
- **macOS can kill a forked child before its exec**: libnotify's fork handler
  aborts while another thread is in that library's first setup. The child ends
  with signal 9. 80 of 36,000 died so in a test program, and none of 18,000
  spawned.
- **So that setup is finished before the first fork**, by reading the time zone:
  0.4 ms once, on the thread that starts the program. We still fork for a pane's
  shell, a host's daemon and any program of an app run from a terminal. With
  another thread in the setup, 2 to 10 in 100 died without it and none of 6,400
  with.

## Ptys and exits

- **A pty's open is tried up to five times on macOS's -6**: XNU's
  kernel-internal `EREDRIVEOPEN` reaches us from `openpt` or the replica's open
  in about one run in four of `tests/sessions.rs`, and opening again succeeds.
- **A child's exit is awaited, not waited on a thread**: tokio reaps it on
  SIGCHLD on macOS and through a pidfd on Linux, and reaps one let go of
  unawaited when it ends.
