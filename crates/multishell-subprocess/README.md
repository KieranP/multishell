# multishell-subprocess

Finds a program someone else wrote, runs it away from this process's terminal,
stops it, and says how it ended and what it used.

## What it leaves out

It depends on no other crate of ours, and does not know what a program is run
for. Which program, its words and its time limit come from the caller, so git,
`gh`, a hook and an agent all start, stop and get recorded one way.

## Main modules

- `launch`: a program started in a session or a group of its own.
- `program_output` and `program_exit`: what it writes, and how it ended.
- `running_program`: one awaited to its end, a time limit or a stop, by a caller
  that reads its output itself.
- `bounded_run`: the same, with the output kept.
- `process_group`: signals to a program and all it started.
- `pty`: a new pseudoterminal pair.
- `executable`: a program found on a search path the caller gives.
- `login_shell`: which shell is the user's.
- `inherited_variables`: those a launching shell kept about its own session,
  which no program here is given.
- `exit_usage`: the processor time and the most memory a program used, read
  before it is reaped.
- `run_recording`: what was run while the debug tools are on.
- `process_table`: a process's parent, name, children and arguments.
- `kernel_values` and `proc_files`: what macOS and Linux say of a process.

## Read more

- [starting-programs.md](../../docs/develop/starting-programs.md): sessions,
  groups, forks and exits.
- [macos-and-linux.md](../../docs/develop/macos-and-linux.md): what stands in
  for what on each system.
- [layout.md](../../docs/develop/layout.md): which crate code goes in, and why.
