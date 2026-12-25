# Background shells, wake-ups and nested workers

An agent can leave work running past its turn: subagents and background shells,
which the app calls workers. This file says when a pane with such work is Done,
how Claude's own list of it is read, and how workers launched by workers are
drawn. "Out" means started and not ended, and the roster is the list of workers
the daemon keeps for a pane ([subagents.md](subagents.md)).

## Shells as workers

- **A shell the agent backgrounded is a worker too**, as a subagent is.
  Otherwise a pane waiting on a build it started shows Done, then Idle once
  looked at.
- **A background shell ends when its process exits**, as no hook or notification
  type says so. Its pid goes on the roster and the pid poll takes it off, which
  pays the Done as the last worker out would.
- **Gemini's Stop lists no shells, so the helper looks for them.** No tool call
  is in flight at a Stop, so any tool shell still alive under Gemini is one it
  backgrounded.
- **Such a shell is known by a marker, not by being a child of Gemini**: MCP
  servers and other helpers are children for the whole session and would hold
  every Done forever.
- **The marker is `/gemini-shell-` in the arguments**, the temporary directory
  of the wrapper every shell-tool command runs in. Its `!` shell mode and its
  MCP servers lack it. This is how Gemini happens to start a shell, not a
  contract: if it changes, nothing matches and a pane goes Done early, which is
  better than Working for good.
- **One place per pid however many Stops name it**, since a turn woken by the
  shell's output stops again with the shell still listed until the poll sees it
  go.
- **An unnamed worker's end never takes a shell off the roster.** No hook ends a
  shell, and one taken off that way would no longer be polled.
- **Cost: a pid reused before the poll looks holds the Done** until the new
  process goes, the poll seeing only that the number is alive.
- **A subagent's own shells end with it**: Claude kills them as the subagent
  exits, and sends the main agent what they would have told it.

## Who wakes, and who pays the Done

- **Some agents take another turn when work they left out ends. That turn's Stop
  pays the Done, never the last worker out.** Paid at the worker's exit, the
  pane announces Done, then Working, then Done again seconds later, with two
  banners.
- **Claude, Copilot and OpenCode always take that turn**: the work's end reaches
  the model as a message, in OpenCode for a cancelled child too.
- **Gemini takes it only where steering is on and a finished shell injects or
  notifies.** Both settings are read at each Done, in Gemini's own order: system
  defaults, the user's, the project's in a folder Gemini trusts, then the
  system's.
- **Gemini's system settings are in `/etc/gemini-cli` on Linux** and in
  `/Library/Application Support/GeminiCli` on macOS, as its configuration
  reference says.
- **Codex takes no turn**: it records a child's answer with
  `trigger_turn: false`, so the last worker out pays the Done.
- **Under an empty `HOME` Gemini's settings are read from Node's temporary
  directory**, where Gemini itself reads them. Read from anywhere else, steering
  goes unseen, and Done comes at the shell's exit and again at the turn's Stop.
- **A key named twice in Gemini's settings or trust rules takes its last
  value**, as Gemini's `JSON.parse` does. Taking the first would leave the app
  waiting on a turn Gemini never starts, or announcing Done twice.
- **A cancelled worker wakes nobody, and its end says so.** As the last out it
  pays the Done, unless a turn is under way: that turn's own Stop will, and
  paying at the cancel would announce Done twice.
- **No timer pays the Done**: only the agent's own Stop with nothing out is
  Done. A fifteen-second fallback fails on real transcripts. Of 266 woken turns
  15 took longer than that to report, up to 58 seconds, so the timer would have
  announced a Done mid-turn, and in 13 of them the Stop would have announced
  another.
- **Cost: a wake-up that never comes leaves the pane Working** until the next
  prompt, the agent exiting or the user's clear, as an interrupt does. In the
  same transcripts 128 of 129 background launches woke the agent, and the agent
  itself stopped the last mid-turn.
- **Before a Stop that lists nothing is held, processes already gone are swept
  off the roster**, for an agent that takes such a turn. A shell's exit reaches
  the agent at once and the poll up to two seconds later, and a Stop held for a
  shell already gone would leave nothing to pay the Done.
- **A worker first heard of after such an agent's Stop was out at that Stop**:
  agents launch workers only inside a turn, so its start only landed late. The
  Done and its banner are withdrawn, and the turn the worker's end wakes pays
  it. Paid at the last one out, a late start meant three banners.
- **A new turn keeps background work**, meaning work a list named or a launch
  result announced. A worker's answer reaches the agent as a prompt, and a
  prompt otherwise keeps only what the last Stop saw out, which would drop
  workers launched since. Claude's `Interrupt` keeps it too, as Esc on the agent
  leaves that work running.
- **Ctrl+C at Claude's idle prompt does end its background work, and no hook
  says so.** Its OSC 7501 reports do ([program-status.md](program-status.md)). A
  pane on hooks alone holds Working until the next Stop's list leaves that work
  out.
- **The last worker out leaves a woken turn's own prompt on the dot.** The user
  still has a dialog to answer, and that turn's Stop pays the Done.

## Claude's Stop list

- **Claude's Stop lists what is still out**, in `background_tasks`, and that
  list becomes the roster. A worker it leaves out has ended whatever its hooks
  said, and one it names is out though its start has not landed.
- **The list is needed because a hook cannot be relied on for an end.** Nothing
  documents whether a subagent's end is awaited before the parent hears of it,
  or whether TaskStop fires one at all. A Stop held for a worker already gone
  leaves the pane Working until the next prompt.
- **The list says which workers ended, not the transcript**: it is a hook field
  Claude documents for telling a finished session from one waiting on its work.
- **Claude's shells come in the list under its own id for them**, so no process
  is looked for. Claude wakes at each shell's exit, so the next Stop's list is
  how a shell's end is learned.
- **A task can end too late for its notice to join the turn and too early for
  the list.** The Stop does not list it, and Claude starts a turn over it
  milliseconds later. In real transcripts 87 of 241 woken turns began under two
  seconds after the Stop, each a second Done.
- **So at Claude's Stop the transcript is read for a notice queued since the
  last Stop and not yet delivered**, and one there holds the Done as a worker
  out would. Replayed over every Stop in those transcripts, this caught all 80
  queued before the Stop began, the list held the rest, and every Stop it held
  was followed by a turn. The transcript's format is not a contract: if it
  changes nothing is found, and the cost is a second Done, not Working for good.
- **Only kinds of work whose end is announced to the model count**: subagents,
  shells, workflows, MCP tasks and cloud sessions. Claude's binary ends each of
  them with a task notice to the main agent.
- **The other kinds are left out, as counted they would hold the pane Working
  for good**: a teammate, listed while idle and announcing its idle rather than
  its end; memory dreaming and the auto-mode scan, which end unannounced; and
  every `monitor`. A kind Claude adds later is left out too: an early Done is
  the lesser harm.
- **No `monitor` counts, not even the Monitor tool's.** A plugin's or a
  persistent monitor and the ambient artifact watchers run as long as the
  session, and one that will end lists exactly as they do, `command` and all
  (read from 2.1.332's binary). Cost: a pane on hooks alone goes Done while a
  bounded Monitor runs.
- **Code Mode's background scripts, listed as `code`, are left out as well**:
  whether one's end wakes Claude is unread in 2.1.332's binary and waits on a
  captured run (develop/tests/conventions.md).
- **The list's ids are the hooks' `agent_id`**: Claude names a subagent's task
  by the id it launches it under, read from 2.1.283's binary.

## OpenCode

- **OpenCode's plugin sends its own list at the parent's Done**: the children it
  saw start and not end. The list outranks what a missed event left behind.
- **It lists only that session's children**, as two sessions in one plugin would
  otherwise list each other's. Under the background service it lists every
  session's, as they all report to the one worktree roster.
- **The plugin sends one report at a time, each once the helper before it has
  exited**, waiting at most two seconds. Helpers started together land in either
  order, and a cancelled child's end landing after the Done that left it out
  would put it back on the roster for good.
- **Of two identical plain Workings waiting to be sent, the later is dropped**
  where only plain Workings stand between them. A helper that hangs holds the
  queue for two seconds, so a burst of tool calls could queue minutes of
  reports. With a prompt between them both stay, as the second is what clears
  the prompt.
- **OpenCode's woken turn runs no prompt hook**: a child's end reaches the
  parent as a synthetic message, so the plugin reports that turn's start as a
  plain Working. Read as a new turn, it would empty the roster of the children
  still out. A prompt naming no session starts no turn either, for the same
  reason.

## Counting, the close guard and the poll

- **Shells and subagents are counted apart** wherever a label counts workers, a
  shell not being a subagent to anyone reading the label.
- **A sweep takes every dead agent before any dead shell.** An agent gone with
  its shell takes the shell with it. Taken first, the shell would announce a
  Done for a dead agent.
- **Closing and quitting ask about a working agent, not about a running
  command**, or a plain `make` would ask to be confirmed. An agent typed with no
  hooks installed counts, as the command named it.
- **The daemon polls an agent's pid whenever one has reported**, every two
  seconds until the agent goes, with the board up or not: the daemon does not
  know whether a board is open. Cost: one `kill(pid, 0)` per watched pid per
  tick.
- **What covers the tabs hides their panes from view**: the board, Debug Info,
  or the pane of a worktree being created or removed, a failed one until its
  Dismiss. Behind any of them no Done counts as seen and no banner is held back,
  or a Done behind a refused removal would raise neither dot nor banner.

## Nested workers

- **A worker another worker launched is listed under it**, as Claude's own list
  draws a skill's workers under the skill. Listed flat, a review with eight
  workers under it reads as nine unrelated ones, each called `general-purpose`.
- **No hook payload names a worker's parent**, checked for Claude 2.1.292 and
  Codex 0.160.0 against the schemas in their binaries. Copilot's end names the
  conversation it ran under, too late to list it there.
- **Claude writes it beside the transcript instead**:
  `<session>/subagents/agent-<id>.meta.json` holds `parentAgentId`, absent for
  the agent's own, and the `name` a skill runs under or the task's
  `description`, which is what its own list shows.
- **The file is read at a worker's first tool call, so until then it sits at the
  top**: Claude runs the start hook before it writes the file. In a real review
  the file came 30 to 65 ms after the worker's first transcript line and 5 to 11
  seconds before its first tool call.
- **The file is not a contract.** If its format changes, every foreground worker
  is listed at the top, named by its kind, and no state is affected.
- **The id goes into a path, so only letters, digits, `-` and `_` are
  accepted.** A parent named with anything else is no parent.
- **OpenCode's plugin names a child's parent where that parent is itself a
  child**. Codex records its own in the child's rollout file, but whether a hook
  names that file inside a worker is unread, so its workers stay flat.
- **A worker whose parent is not out is drawn at the top**, as is one in a loop
  of workers naming each other, so nothing out goes unlisted.
- **The chip counts every worker**, nested or not: it says how much is out, not
  how many the agent launched itself.
- **A screen reader hears each nested worker as under its parent**, by name, as
  the chip is read as one string, not as rows to step through.
- **A Stop's list keeps every worker under one it names.** Claude lists only
  background work (read from 2.1.292's binary), so a foreground worker launched
  by a background one is not in the list though it is out.

## A worker's end

These rules are Claude's alone. "The list" is the one its stops carry.

- **The chip's list follows Claude Code's own panel**, read from 2.1.292's
  binary, but draws every level: it has no viewed agent whose level to follow.
- **A worker's SubagentStop is not its end.** Claude fires one whenever a
  worker's turn ends, and a worker waiting on its own workers or a backgrounded
  shell ends its turn to wait. Read as an end, a parent waiting on five workers
  would go at once, and so would each of the five that waits on a shell.
- **Claude's list decides background work.** Every Stop and SubagentStop lists
  the whole session's work in flight, and a background worker is in it until its
  run returns, its own last stop included. So a worker its own stop lists is
  paused, and one an earlier list named has ended when a later list leaves it
  out. Foreground work is never listed, so a list ends none of it.
- **A worker that ends while work it launched is still out stays listed**, as
  Claude draws it, and goes with the last of that work. A worker that has gone
  is remembered, so a child whose parent is named late is still drawn under it.
- **What a worker launches is put under it at the launch**: the result Claude
  hands PostToolUse names the shell (`backgroundTaskId`) or the background
  worker (`agentId`, with its name and description). Otherwise a parent that
  paused before its children's first tool call would hold none of them, and a
  shell would have no owner.
- **A killed or failed worker is drawn failed for 30 seconds**, as Claude keeps
  it. A failed row does not hold the Done.
- **A TaskStop marks the task it names failed, with everything under it**, as
  Claude stops them all. A prompt one of them had up goes too: Claude closes the
  dialog, and the pane would otherwise stay Waiting.
- **Esc on a subagent sends nothing, nor does a stop from Claude's task list, so
  both are read from the list.** A worker that finishes always sends its own
  stop before it leaves the list. One that leaves with no stop since its last
  report was killed or crashed. Cost: one killed while paused had sent its stop,
  and is not marked failed.
- **A worker's own stop never puts it back on the roster.** Each hook is its own
  process, so a list can overtake the worker's stop and read the worker as
  killed. The stop arriving after it ends the worker; reviving it would leave a
  Working nothing ends.
- **Only a worker a launch result named is judged killed this way**: OpenCode
  lists its workers too and sends no such stop, and a shell never sends one. A
  command Ctrl+B moves to the background has a launch result naming its task, so
  its kill is marked (probed on 2.1.337).
- **A paused worker leaves the list while its own work runs.** Claude ends its
  run as completed and starts it again when that work reports, so the work
  launched under it keeps it on the roster. The end of the last of that work is
  what wakes it, so it then waits one more list for its start. In a captured run
  that start came in the same second.
- **A background worker whose own stop leaves it out of the list is marked
  failed too**, as the binary's abort path reads; no captured run has sent one.
- **A start for a worker whose `meta.json` exists is a resume**, not a second
  worker: Claude starts a worker again under its id after a SendMessage.

## Reviewed and left as is

- **`--subagent-wakes false`, which nothing in the repository sends**: it is an
  option of `multishell state`, which a user's own script or plugin may send,
  and fields are only ever added.
