# Remote hosts

A project can live on another machine. Its worktrees, terminals, git state and
hooks all run there, so an agent can work on a box with more cores, the right OS
or the data, while the window stays on the desk.
Docs/develop/rust-daemon/remote-hosts.md says how it is built.

## Adding one

- **The header's globe** opens New Remote Project: a host, as `ssh` takes it
  (`build-box`, `me@10.0.0.5`, a `Host` from `~/.ssh/config`), and the
  repository's absolute path there. Add is dimmed until both read right: a host
  that starts with `-` would be an ssh option, and a relative path has nothing
  on this machine to start from.
- **The helper**: `multishell projects add PATH --host HOST` does the same from
  a script. Run in a shell on that host, plain `multishell projects add` adds
  the project there, as a terminal on this machine adds it here.
- **The host is the project's for good.** It is chosen when the project is added
  and never changes; a project that moves is removed and added again.
- **One path, one project.** A project is known by its path, so the same path on
  a second host is refused rather than shown twice under one name.
- **While it connects** the sheet says so, with the spinning dot. A host it
  cannot reach, or a path that is no repository, is said in an alert: ssh's own
  words for the first, so a wrong key or name reads as ssh would say it.

## Reaching the host

- **Your ssh, as you use it.** Multishell runs `ssh` with your config, agent and
  keys and holds no credentials. It never prompts: a host that asks for a
  password or a new host key is unreachable until `ssh HOST` works in a terminal
  on its own.
- **The first connect copies Multishell there**, to `~/.multishell-server/`,
  into a folder only you can enter. The row says _copying Multishell…_ while it
  goes. Later connects find it. A new build of the app copies itself again
  beside the old. A build no app has connected to for a month is removed when
  another build's daemon starts there, unless its own daemon still runs.
- **A host runs Linux on x86_64 or arm64**, of any distribution, or macOS on
  Apple silicon where the app is on a Mac too. Another is _unreachable_, with
  its system named.
- **No other build runs.** Each app build talks only to its own copy, so an app
  and a host never disagree about what a message means.

## In the sidebar

- **The row names its host** after the project's name, in the tertiary colour.
- **Until connected** the folder and name are dimmed as a missing project's are,
  and the host reads _connecting…_, _copying Multishell…_ or _unreachable_.
  Clicking _unreachable_ shows why, in ssh's or the host's words. Multishell
  keeps trying: at once after a drop, then after 1 s, doubling to 30 s.
- **Missing** works as it does here: the host's daemon watches the folder, and a
  project whose folder is gone there gets the question-mark badge.
- **Git state** comes from the host: status, line counts, the merged badge and
  last commits are read where the repository is, and nothing crosses the wire
  but the answers.
- **`~` in the worktree folder setting** is the host's home, since that is where
  the worktrees are made.

## Terminals

- **A tab on a remote worktree is a shell on that host**, started by the host's
  login shell in the worktree, with the same shell integration and states.
- **A dropped connection loses nothing.** The shell keeps running on the host.
  The pane keeps its last screen while the row says _connecting…_, and when the
  host is back the pane redraws from the host's copy of the screen and
  scrollback and carries on. Keys typed while it is away go nowhere.
- **Quitting the app leaves remote shells running**, as a closed laptop lid
  leaves an ssh session's `tmux`. Closing a tab still ends its shell. The host's
  daemon ends on its own ten minutes after the last app leaves and the last of
  its shells exits.
- **Until tabs are saved** a relaunched app opens fresh shells; those it left
  running on the host go on until they exit.

## Why

- **One daemon per host, the same code as the local one.** A remote project then
  works as a local one does, and every local test runs the wire format a host
  uses.
- **ssh rather than a port.** Nothing listens on the network, and access is
  exactly what the user's ssh already grants.
- **Copying the build** rather than asking the user to install one: a version
  mismatch can never happen, and a new host needs nothing but ssh.
