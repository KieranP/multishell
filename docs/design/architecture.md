# Architecture

- **Core owns what exists, the daemon what runs, the app how it looks.** The
  daemon of each host owns its ptys, so core never sees a descriptor or a byte
  stream, and no view starts a program. Cost: what a view needs to know of a
  host crosses a wire, even on this machine.
- **Reconcile, don't command.** One path for tab open and close, worktree or
  project removed, process exited, relaunch. Cost: a session that fails to open
  is removed after, not prevented.
- **Only a user's action passes focus when sessions reconcile.** A refresh runs
  from the watcher, so focusing there would take the keyboard off whatever is
  being typed. Opening a file, showing a pane or running an action in the
  worktree in view does take it, from any field. The exceptions are launch,
  where no field is being typed in; a held-back first tab opening in view
  (terminals/sessions.md); and a command-line request on the worktree in view,
  done as the click it stands for (agents/command-line.md).
- **A shell exiting moves the keyboard only off its own pane**: one in a
  background tab took it from the field being typed in.
- **A refresh still reconciles.** Without it a worktree removed outside the app
  keeps its panes and its shells run on unreachable.
- **Identity is the path.** A minted id would change under persisted selection.
  Cost: moving a repository is a new project.
- **Shell out to git.** libgit2's worktree support is its worst part, gitoxide's
  incomplete, porcelain a stable contract. Cost: git must be installed.
- **Each daemon looks git up once, on its host's login shell PATH**, and again
  after a Refresh in Settings, so installing git needs no relaunch. The PATH the
  Finder or ssh gives misses Nix and version managers. Cost: its first git run
  waits for that capture, 8 s at most. A daemon under test keeps its own PATH
  and never starts the account's shell.
- **The login shell's environment rides on every git run**, so `git-lfs`,
  credential helpers and diff drivers are found too, and a key agent, global
  config or SSH command set there applies.
- **Not its repository variables or locale**: a `GIT_DIR` exported in an rc file
  would aim every read at one repository, and reads and alerts match git's
  English. `LC_MESSAGES=C` asks for it by name, as Homebrew's git takes macOS's
  own language where no locale is set.
- **Apple's `/usr/bin/git` is looked past**, through `xcrun --find git`: the
  shim finds that git again on every call, about 3.6 ms each, 180 ms a tick at
  50 worktrees. Cost: a changed Xcode is not seen until a Refresh.
- **xcrun is not asked where no developer directory exists**, judged off the
  disk in xcrun's own order. With no tools installed it may raise their install
  dialog, on a Mac that may have no project to run git for.
- **Blocking file work goes to tokio's blocking pool**, never an async thread of
  the daemon's, which are only as many as the cores;
  worktrees/line-count-badge.md has the cost.
- **The directory check before a shell starts is the one wait on the main
  thread**, a second at most; worktrees/sidebar.md has why.
- **Both pipes drain at once**, or the second fills its buffer and blocks the
  child. Its output counts as ended 250 ms after it exits, as a server it left
  in the background holds them open. What that server writes is read and dropped
  until it lets go, as closing the pipes would kill it by SIGPIPE. Cost: up to
  two descriptors while it runs.
- **Out of descriptors is an error, never an empty answer.** `git worktree list`
  reading as no worktrees would drop every tab. The limit is raised to 10,240 at
  launch, as launchd starts an app with 256.
- **Core and the daemon name no desktop.** Where to lift a refused permission
  comes from `multishell-platform`, and a desktop that never asks answers
  unavailable, so the page does not promise a dialog nobody will see.
- **Each host's daemon scans its own PATH for what is installed**, off the loop
  that reads requests. It is a stat per PATH directory per catalogue entry, each
  blocking for the mount's timeout where a PATH directory sits on a mount that
  has gone.
- **Only a stop ends a child, never an answer nobody waits for.** A status read
  overtaken by a later one runs to its end, or a `git status` slower than the
  pace of its requests would never land.
- **A child that exits 0 as its timeout fires has finished**, as a hang-up's
  death is never 0. A user's stop stays a stop.

## Reviewed and left as is

- **git's variables are kept once a process, beside a git path that is passed.**
  A value holding both would go through some 130 functions to stop each run
  copying a few dozen names, next to starting a process. The path and the
  variables are set from one answer of the login shell.
