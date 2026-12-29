# multishell-cli

The `multishell` command. It drives the app from a script, reports what a shell
or an agent is doing, and on a remote host runs the daemon. Cargo builds it as
`multishell-cli`, since `multishell` and the app's `Multishell` are one file on
a disk that ignores case. A bundle holds it as `multishell`.

## What it leaves out

It links no GPUI, because hooks start it on every event and a host may have no
display, and no `multishell-services`, because no host runs `gh` or `circleci`.
It decides nothing the app decides: a command is a request over the socket, and
the answer is the app's or the daemon's.

## Main modules

- `helper`: reads the command line and runs its command.
- `commands`: the commands that drive the app, a file a group.
- `control`: sends a request, and words a refusal.
- `reports` and `relay`: what the shell integration sends, one report a run or
  many down one pipe.
- `agent_hooks`: what an agent's hook runs, and adding or removing the hooks.
- `daemon`: a host's daemon, and the relay `ssh` runs to reach it.
- `usage`: the text of `multishell help`.

## Read more

- [helper.md](../../docs/develop/helper.md): the socket, who answers what, and
  what a script can rely on.
- [command-line.md](../../docs/design/agents/command-line.md): why the commands
  are shaped as they are.
- [layout.md](../../docs/develop/layout.md): which crate code goes in, and why.
