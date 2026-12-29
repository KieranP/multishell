# multishell

The app: everything a person sees, a module a feature. It draws the window,
holds what is shown, and asks a daemon for the rest. It builds `Multishell`.

## What it leaves out

- **It never runs git or touches a worktree's files itself.** It asks the daemon
  of the project's machine, this one's too, or a feature would work on local
  projects only.
- **It has no `unsafe`**, which it forbids. What the desktop is asked for goes
  through `multishell-platform`.
- **No word is written in a view.** Each is in `locales/en/multishell.ftl`.

Nothing depends on this crate, so what another one needs goes below it.

## Main modules

- `workspace` and `workspace_state`: the main window, and the saved workspace
  behind it, changed only through `workspace_state::change`.
- `hosts`: the connection to each machine a project is on.
- `sidebar`, `projects`, `worktrees` and `git_state`: the project column.
- `tabs`, `terminal` and `files`: the tab area, its panes and its file tabs.
- `files_panel`, `review_comments` and `services`: the panel beside it, and pull
  requests and CI.
- `agents`, `agent_launch` and `notifications`: agents' states, their dashboard
  and the banners.
- `quick_switcher`, `menus` and `settings`: commands, their keys and options.
- `window_requests`: answers to the `multishell` command.
- `words`: the catalogue, looked up through `t!`.

## Read more

- [app-architecture.md](../../docs/develop/app-architecture.md): where state
  lives, and who may change it.
- [DESIGN.md](../../docs/DESIGN.md): what each feature does, and why.
- [layout.md](../../docs/develop/layout.md): which crate code goes in, and why.
