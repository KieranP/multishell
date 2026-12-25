# multishell-daemon

What runs on the machine a worktree is on: its shells and their sessions, git
and the file watcher, hooks, and the socket the `multishell` command speaks to.
The app is its client, over one protocol whether the daemon is in the app's own
process or on a host reached with `ssh`. Both ends of that protocol are here.

## What it leaves out

- **GPUI**, as a host may have no display.
- **`multishell-services`**, as every `gh` and `circleci` runs on the app's
  machine. A test in `multishell-packaging` holds both of these.
- **Words for the user.** It answers with data, which the app or the command
  puts into words.

## Main modules

- `sessions`, `pty` and `terminal_snapshot`: a terminal each, its agent's state,
  and what an app that reattaches is sent.
- `protocol`, `connection` and `client`: the frames, and the two ends of them.
- `host_daemon` and `remote_host`: the daemon a host keeps running, and the
  app's side of reaching it.
- `helper_socket` and `control`: the command's socket and what travels on it.
- `agent_hooks` and `shell_integration`: what agents and shells report through.
- `git_watch`, `worktrees` and `file_reading`: git's state, worktrees made and
  removed, and what a file tab shows.
- `login_environment`: the variables a terminal on this host has.

## Read more

- [overview.md](../../docs/develop/daemon/overview.md): the protocol and what
  runs where.
- [remote-hosts.md](../../docs/develop/daemon/remote-hosts.md): the daemon on
  another machine.
- [layout.md](../../docs/develop/layout.md): which crate code goes in, and why.
