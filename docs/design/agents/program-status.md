# Program status over OSC 7501

OSC 7501, the program status protocol, is a terminal escape by which a program
says what it is doing. This is how such reports decide a pane's dot.

A program keeps one **record** of its own and may keep a **child record** for
each background task. From its first report until it leaves, it has a **hold**
on the pane's dot, and the agent's hooks no longer move it. The program holding
a pane is its **holder**.

## Reading the reports

- **A program's own report beats a hook's reading of it.** Claude Code and Codex
  report working, waiting, done and failed from the state they draw. The hooks
  only give events to work it out from, and the rules in
  [background-work.md](background-work.md) exist to undo what that gets wrong.
- **Hooks still list the workers**, as Claude's child records carry an id and a
  title only and Codex sends none. So during a hold an agent's hook reports keep
  the roster and move nothing else, bar what "Beside the hooks' roster" says.
- **The roster keeps its turn rules under a hold**: a Stop keeps the workers
  still out, and an Idle or a failure ends them. Without that, Codex's next
  prompt would drop a worker still running, and its interrupt would leave killed
  ones standing.
- **The daemon answers the protocol's `?` query with Ghostty's own reply**, the
  states and kinds Ghostty's parser accepts. Claude asks first and reports
  nothing without the answer; Codex reports to any terminal outside an old VTE.
- **`progress` and `title` are not read yet**, though the parser hands both
  over.
- **A clear in a pane no program holds moves nothing**, as every full reset of
  the terminal sends one. `tsc --watch` resets it on every rebuild, which would
  take the shell's Working away.
- **In its screen-reader mode Claude marks turns with OSC 133**, as a shell
  marks commands, so there a turn's end ends the hold until the next report.
  Read from 2.1.319's binary.
- **`CLAUDE_CODE_DISABLE_TERMINAL_TITLE` turns off Claude's OSC 7501 too**, and
  the pane falls back to its hooks. 2.1.337's binary gives that variable as the
  reason it skips the query.

## What moves the dot

- **The dot shows the most urgent record.** A child working or asking outranks
  the program's own finish, so the Done of a turn that leaves background tasks
  running waits for the last of them.
- **A child's own Done or Failed moves nothing**: the program's own record says
  how the whole ended.
- **A program that reports only children is Working for as long as it holds**,
  as any foreground command is, or the dot would stay Waiting once its last
  question was answered.
- **Only a working or asking child is kept, up to 64.** Finished children a
  program never clears would otherwise fill the places, and a later question
  would be dropped.
- **Only a change of the dot is news.** Claude rewords its Working as its task
  summary moves, and a report that keeps the state raises no banner.
- **A Done the user has seen stays cleared** while the program keeps repeating
  it.
- **A finish with no work before it took no time**, or a quick Done after an
  Idle would raise a banner for minutes never spent.
- **Codex turns its Done and Failed to Idle at the user's next key, paste or
  click**, so typing into a pane that failed clears it.
- **A Waiting raises its banner as the report lands.** By hooks Claude's banner
  comes six seconds after the prompt, and a prompt answered sooner raises none.
  Cost: a quick prompt in a background pane raises a banner that is withdrawn as
  the state moves.
- **A title change or a bell leaves a held dot alone**, as the program has said
  what it is doing.
- **The command's end and the shell's report after a program's finish are no
  news**, whichever comes first. A failing exit after a Done still lands its
  Failed.
- **Nor is a hook's Idle, or a late Stop repeating the finish**, once the
  program has left: Claude's session end can land after its clear.
- **A program that is not an agent counts as a command**: its Working asks
  nothing at a close or a quit, and a quick one raises no banner. It is timed
  from the shell's report of the command, so one reporting only its Done has a
  time too. An agent's turn is not timed.
- **A question such a program leaves unworded reads as the plain Waiting**, as
  the app's own wording names an agent.

## The hold

- **The hold lasts from the first report that keeps a record to the program's
  own clear**, which it sends as it exits. A finish stays on the dot past that
  clear.
- **A child's clear that leaves no record does not end it**, or a deploy that
  reports only per region would lose its Working while it ran.
- **The user's Clear ends it too**, or a program gone without a word would mute
  the hooks for good. So do the shell's next report and the command's end.
- **The program is known by the pane's foreground process when its first report
  lands**, and that pid is polled for as long as the hold lasts, so a killed
  program lets the dot go. Later reports do not change the pid: a child of the
  program may be in front by then. Cost: one signal check per holder at each
  poll.
- **Where no foreground process can be read, the pid the agent's hooks gave is
  used**, never the shell's own, which outlives the program.

## Which agent it is

- **The `app` in the program's own record names the agent** where the app knows
  the name: `claude-code` and `codex`. A child record's `app` is not read, as a
  child may name another program.
- **The agent is settled once for the hold.** A later report naming no `app`
  would otherwise turn Claude into a command, and an agent a deploy tool ran
  would become the tool.
- **A program whose `app` is not known is the agent its hooks name.**
  Antigravity is one, as its `app` has not been read from its binary. Taken for
  a command it would have its hooks muted, its turns timed and its questions
  worded as a command's. Its own clear takes the agent off the prompt, as a pane
  with no shell integration has no other sign.
- **An agent the holder runs from its own tool shell is nested, and its hooks
  move nothing**, or its Stop would rewrite the holder's workers. It is known
  only by being a different agent. A pid test would fail where a wrapper leads
  the process group, as with npm's Codex, `caffeinate claude` or `op run`, and
  take the agent's own hooks for a nested one's.
- **The agent's directory is forgotten as it leaves the prompt**, or files
  dropped on the pane's next agent, one with no hooks to name a directory, would
  be written against the last one's.

## Beside the hooks' roster

- **A program's Done waits while the roster holds work**, and the dot stays
  Working. Claude can drop a running subagent's record before the subagent ends,
  and each such turn would announce Done twice.
- **What then lands that Done depends on the agent.** Where a worker's end wakes
  it, as Claude's do, it is the program's next Done. Otherwise the last worker
  out lands it, with the program's own words. That is so for Codex, which takes
  no turn for its workers, for a cancelled worker, and for a Stop whose list
  ends the work.
- **A Done held so was never shown**, so the command's end or the shell's report
  can still land it.
- **A worker first heard after the Done landed puts the dot back to Working**
  and withdraws the banner.
- **Claude holds its own Done while a Monitor runs**, so the roster leaving
  every `monitor` out costs nothing under a hold
  ([background-work.md](background-work.md)). Watched on 2.1.332.
- **A child cleared while the program rests takes its worker off the roster.**
  Ctrl+C at Claude's idle prompt stops its background work with no hook: Claude
  only reports Done and clears each child, and the roster would hold the dot at
  Working for good (probed on 2.1.337).
- **A child cleared while the program works is left to the hooks**, as Claude
  clears a resumed subagent's record and sends it again straight after.
- **A Done landed by such a clear raises no banner** for an agent that wakes
  after its workers. Claude's own turn announces a Done a moment later, so there
  would be two. After Ctrl+C the user is already at the prompt.
- **A background agent cleared so with no stop of its own is drawn failed**, as
  one a list leaves out is. One that finished shows failed for the moment until
  its stop's hook lands and takes it off.

## Reviewed and left as is

- **A background agent cleared at rest ends the work under it**: the probes saw
  Claude clear a paused agent's record only mid-turn, which is left to the
  hooks. Reopen with a capture of a clear at rest.
- **The no-banner rule reads the last Stop's `resumes`**, which an interrupt
  settles away: a banner would need Claude to report Done after an interrupt
  with no Stop, which no capture shows.
- **An `Interrupt` naming a subagent would idle the pane on hooks alone** but
  not under a hold: the captured one names none.
- **The pid is read when the daemon handles the report**, not when the program
  wrote it: a report raced by the program's own exit names the shell for one
  report, which the next report, the command's end or the poll puts right.
- **A nested interactive zsh's exit report ending the hold**: unread whether an
  agent starts one that loads our integration. Hooks alone have the same
  exposure, and the program's next change of state takes the dot back.
- **The user's Clear lets a live program's next Done land**: Clear is for a
  program gone without a word, and one still running that reports again is news.
  Claude repeats a Done only when its words change.
- **The shell's socket report overtaking the program's last OSC 7501 report**:
  unproven. The program writes its report to the pty before it exits and before
  the shell's precmd runs, and the daemon reads the pty as it arrives.
- **A full reset during a hold settles the hooks' roster**: it sends the same
  clear as the program's exit, which must settle it. A program that survives its
  own terminal's reset reports again and the hooks list again.
- **A background job's OSC 7501 report takes the hold**: nothing says which job
  wrote to the pty, and the shell's own report of the next command ends the
  hold. Traced through the code only; no agent backgrounds itself.
- **Claude's screen-reader mode loses its directory at each turn's end**: there
  a turn's end is a command's, which takes the agent off. Its next hook report
  names the directory again.
- **A reworded report compares the pane's whole state**, every few seconds,
  fewer than the hook events it stands in for.
- **The program's exit clear after the user's Clear leaves its hooks' agent**:
  the Clear ended the hold, so the clear finds none to end. It needs a pane with
  no shell integration and the board closed as well.
- **A remembered finish muting the ssh session's own Done**: only where the
  program's command was the last the remote shell ran before the user left. Any
  later remote command's end spends it.
- **An agent of the same kind run inside the holder counts as the holder**: its
  hooks list workers and may rewrite the roster at its Stop. Hooks alone have
  the same exposure, and only the agent tells nesting apart. Its prompt also
  moves the conversation the tab resumes, as a `/clear` must.
- **A session-end hook after the program's clear names the agent again**: an
  unknown program's next hold in that pane adopts the name. It needs no shell
  integration, the board closed and such a program next.
- **An unknown program's hold takes the first agent a hook names during it**: an
  agent the program runs before its own hooks speak is taken for it. A pid
  cannot tell the program's own hook from a nested one's.
- **A one-shot program that reports and exits before its report is handled holds
  the shell's pid**: nothing then tells the pane's shell from a foreground
  program. The shell's own report or command end ends the hold wherever the
  shell has our integration.
- **A hold ended through the hook's pid does not leave its agent at the
  prompt**: that pid is the one the hooks' agent map carries, and the sweep
  forgets every agent reported under a gone pid.
- **A held Done has its own last-worker-out path beside the Done a Stop owes**:
  the program's Done lives in its records, which its next report rewrites, and
  its wake is that report. Folded into the stored owed Done, both would need
  undoing at every report. No input yet makes the two disagree.
