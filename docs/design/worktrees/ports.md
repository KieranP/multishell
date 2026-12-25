# Ports per worktree

The block of ports each worktree's shells are given.

- **Each worktree holds a block of ports, and its shells get the first in
  `MULTISHELL_PORT`**, so dev servers in two worktrees, or two projects, never
  collide. A bare repository has no shells and holds none.
- **Blocks are unique within one copy of the app only.** A debug build keeps its
  own state file, so it hands out 3000 again beside the installed app. Cost: a
  debug build's servers stay clear only under a starting port of its own.
- **The block is stored as an index from a global start**, not as a port, so a
  change of start or size moves every block's ports and no worktree with a port
  changes block.
- **A worktree's block goes when the app forgets the worktree**, so one removed
  outside the app frees its block at the next refresh.
- **A block that would end past 65535 is not given**, and a caption in Settings
  names every such worktree. A setting that moves a held block past the end
  leaves it held until a lower block that fits is free, and the worktree moves
  there. So the next new worktree does not take a block another is waiting for.
- **What the app itself was started with is dropped at launch**, as mise's state
  is (terminals/sessions.md). A debug build started from a pane would otherwise
  hand that pane's port, session and socket on to its own shells and hooks,
  whose reports would reach the other app.
- **A setting that leaves a worktree without a port gets a caption, not an
  alert.** The defaults leave 6,253 blocks, so in practice only a change of
  start or size does it, and the caption says so where the change was made.
- **An alert comes only when a created worktree gets no block.** The create
  raises it and never over another alert, as the caption keeps the record.
- **That alert is not the answer to a command line request**, or a
  `worktrees add` that succeeded would read as refused.
- **A stored block no setting could fit is given again on load**, and a port
  field of the wrong type or out of range costs only itself, not the sidebar. A
  hand-edited index can be as large as 10^18.
- **The pre-create hook gets no port**, as the block comes with the refresh
  after `git worktree add`.
- **A worktree added again outside the app at a path being removed takes a fresh
  block**, never the one the removal's hook may be stopping servers on. That
  block goes to no other worktree either until the removal ends.
- **Costs of a port read once, as a shell starts**: a tab dragged to another
  worktree keeps the old one's port, and after a change of start or size a new
  shell can be given a port an open one still uses, both until reopened. A
  worktree removed outside the app frees its block at once, whatever it left
  listening.
- **Settings clamps a start or size; `config global` refuses one**, as with the
  hook timeout. A typed field has no way to show a refusal, and a command line
  write has to read back as given or not be written.
- **No window shows the port**; the variable and `worktrees show` are enough.
  Cost: nothing checks whether another program already holds a port in the
  block.
