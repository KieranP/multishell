# multishell-core

What a state file says: the saved workspace of projects, worktrees, tabs and
settings, and the one store that loads, changes and saves it. The catalogues of
agents, editors and shells are here too, and the process's own log.

## What it leaves out

It starts no program, links neither GPUI nor tokio, and depends on no other
crate of ours. The daemon, the `multishell` command and the app all link it, and
the first two run on machines with no display. It knows which agents exist, not
whether one is installed: a daemon looks, on the machine that would run it.

## Main modules

- `model`: projects, worktrees, tabs, review comments and settings as plain
  data.
- `store`: `WorkspaceStore`, the only thing that changes the workspace, and the
  state, review and `.multishell.json` files it reads and writes.
- `shared`: ids, dates, layouts, the JSON encoder, and the terminal values the
  window and the daemon must agree on.
- `integrations`: the catalogues of agents, editors and shells, how a line is
  quoted for each shell, and the variables a pane is given.
- `file_write` and `on_disk`: a write that lands whole or not at all, and what
  is at a path.
- `process_log`: what `multishell debug log` prints: this process's errors, the
  Ghostty config lines it left out and the status reports of programs in its
  terminals.

## Read more

- [layout.md](../../docs/develop/layout.md): which crate code goes in, and why.
- [state-on-disk.md](../../docs/develop/state-on-disk.md): every file the app
  keeps.
- [state-and-store.md](../../docs/design/state-and-store.md): why the store
  repairs what it loads.
