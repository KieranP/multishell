# Remote hosts

A project can live on another machine. Its worktrees, terminals, git state and
hooks all run there, so an agent can work on a box with more cores, the right OS
or the data, while the window stays on the desk.
docs/develop/daemon/remote-hosts.md says how it is built.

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
  words for the first, so a wrong key or name reads as ssh would say it. Cancel
  closes the sheet and leaves the add to finish, so its failure is still said.

## Reaching the host

- **Your ssh, as you use it.** Multishell runs `ssh` with your config, agent and
  keys and holds no credentials. It never prompts: a host that asks for a
  password or a new host key is unreachable until `ssh HOST` works in a terminal
  without asking.
- **ssh rather than a port.** Nothing listens on the network, and access is
  exactly what the user's ssh already grants.
- **The first connect copies Multishell there**, to `~/.multishell-server/`,
  into a folder only you can enter, so a new host needs nothing but ssh. The row
  says _copying Multishell…_ while it goes. Later connects find it.
- **Each app build talks only to its own copy**, so an app and a host never
  disagree about what a message means. A new build of the app copies itself
  beside the old. A build no app has connected to for 30 days is removed when
  another build's daemon starts there, unless its own daemon still runs.
- **A host runs Linux on x86_64 or arm64**, of any distribution, or macOS on
  Apple silicon where the app is on a Mac too. Another is _unreachable_, with
  its system named.
- **One daemon per host, the same code as the local one.** A remote project then
  works as a local one does, and every local test runs the wire format a host
  uses.

## In the sidebar

- **The row names its host** after the project's name, in the tertiary colour.
- **Until connected** the folder and name are dimmed as a missing project's are,
  and the host reads _connecting…_, _copying Multishell…_ or _unreachable_.
  Clicking _unreachable_ shows why, in ssh's or the host's words. Multishell
  keeps trying: at once after a drop, then after 1 s, doubling to 30 s. Adding a
  project on a waiting host tries it at once.
- **Missing** works as it does here: the host's daemon watches the folder, and a
  project whose folder is gone there gets the question-mark badge.
- **Git state** comes from the host: status, line counts, the merged badge and
  last commits are read where the repository is, and nothing crosses the wire
  but the answers.
- **Pull requests and CI are read from this machine**, with its `gh` and
  `circleci` and their logins, so a host needs neither and its rows keep their
  marks while it is away (services/reads.md).
- **`~` in the worktree folder setting** is the host's home, since that is where
  the worktrees are made.

## When the connection drops

- **A click that needs an away host says so**, as the helper does: _Cannot reach
  box_, with ssh's own words where the last try to connect failed. The New
  Worktree sheet stays up with what was typed.
- **A drop before git is asked to act reads the same**, not as a hook that
  refused. Cost: a pre-create or pre-delete hook under way runs on there, and
  runs again with the next try.
- **A drop once git was asked says the host may still finish**, since its daemon
  carries on with what it was sent: an add, a removal, a fetch, a merge, a
  rebase, an abort or a push. Called a failure, the worktree would then show up
  made or gone, or the branch moved. The fetch before a merge or rebase says
  only that the host cannot be reached, as nothing in the worktree has moved.
- **Nothing is taken up again when the host is back.** The list is read again
  and shows how it ended. Cost: a worktree added that way has none of its files
  placed and no post-create hook run, and one removed leaves its post-delete
  hook unrun and its branch behind. The alert says so, and the user does them by
  hand. Taking up again needs each step saved and matched to the host's own
  record of it, for a drop inside a few seconds.

## Terminals

- **A tab on a remote worktree is a shell on that host**, started by the host's
  login shell in the worktree, with the same shell integration and states.
- **A dropped connection loses nothing.** The shell keeps running on the host.
  The pane keeps its last screen while the row says _connecting…_, and when the
  host is back the pane redraws from the host's copy of the screen and
  scrollback and carries on. Keys typed while it is away go nowhere.
- **A forwarded ssh agent comes back with the connection**, in the shells left
  running too, where your ssh config forwards one.
- **A host that rebooted keeps its tabs too.** Its shells are gone, so each pane
  starts afresh where it was, as after a relaunch: an agent's picks up its saved
  conversation, and an action is not run again.
- **Quitting the app leaves remote shells running**, as a closed laptop lid
  leaves an ssh session's `tmux`. The host's daemon ends on its own about ten
  minutes after the last app leaves and the last of its shells exits.
- **Closing a tab ends its shell**, as removing its worktree or project does,
  opened since the launch or not, and so does running its action again. Where
  the host is away the shell ends once it is back, though the app quit in
  between: the close is kept in the state file until the host has answered it. A
  tab closed before its host was reached never starts its command.
- **A removed project's host is not tried for ever.** Where a close is still
  owed there and it cannot be reached, it is tried again only at the next
  launch, or as soon as a project names it. Trying on would run ssh to a host
  the user took away, with no row to show it. Cost: those shells run on until
  then, and for good where neither happens.
- **A relaunched app's tabs find the shells they left running**, by each pane's
  saved id. One whose shell has exited since starts a new one.
