# Subagents and the worker roster

How each agent's subagents are counted on a pane, what they owe and what they
hold, and the chip that shows them.

## When a turn is over

- **The agent stopping is not the turn ending.** A subagent launched in the
  background runs on past the Stop and its tool calls keep reporting, so taken
  at its word the pane would go Done, Working and Done again for each, with a
  banner every time.
- **So a Stop with subagents still out is held as Working**, and the last one to
  end lands the Done the Stop owed. This is why the subagent start and end hooks
  are asked for.
- **The daemon keeps the roster of subagents out**, as each hook is a fresh
  process with nothing to remember. An agent that reports no subagents never has
  a Stop held.
- **A worker's start and end leave a Waiting or a Failed where it is.** A
  background worker ending while a prompt is up must not withdraw the prompt's
  banner, nor replace its words on the card.
- **A tool call inside a worker is work, as the agent's own is.** Where a
  worker's tool raised a prompt, that worker's next call clears it, and the
  agent's own does not.
- **An interrupt kills workers that then send no stop**, and most agents fire no
  hook for it either. Codex's `Interrupt` reports Idle, which clears the pane
  and its roster. Claude's reports an Idle that keeps its background workers,
  which an interrupt leaves running. Esc at Claude's idle prompt interrupts
  nothing and sends nothing.
- **The prompt that starts the next turn says the last one is over**, so it
  clears what that turn owed or asked, before its own Working lands.
- **That prompt keeps the workers the last Stop saw still out.** Those are
  background ones, as a foreground worker always ends before its agent's Stop.
  Codex's and Copilot's Stops list no workers, so dropping them here would show
  Done while one still ran.
- **It drops every other worker but background work a list or a launch result
  named**, as an interrupt could have killed one without a word. Cost, for an
  agent with no interrupt hook: the chip stands from the interrupt to the next
  prompt, however long. The pid poll cannot help, as the agent is alive at its
  prompt.
- **A Stop counts a worker as still out only if it was heard from since the Stop
  before**, by a hook or by a list naming it. One whose end was lost falls
  silent, and would otherwise hold a Codex or Copilot pane Working for good.
- **A kept worker that was killed goes when the agent next says so**: Claude's
  Stop and OpenCode's Done leave it out, and Codex's `Interrupt` clears
  everything. Cost: where nothing says so, it holds the pane Working until the
  pane is cleared or the agent exits. A Copilot worker cancelled from its task
  list may be one.

## The roster

- **The roster keeps one place per worker id**, as every hook inside a worker
  names it.
- **It holds 64 places, and one more that every worker past them shares.** The
  shared place keeps their ids, so the count stays true. Dropping the oldest
  instead would land a Done while it still ran. Cost: a background shell past 64
  is dropped, as is a worker past the shared place's 1,024 ids.
- **The tool a worker is in is not shown**, though the payload says. It changes
  with every call, which made the list flash.
- **No task description from a worker's own hooks**: no agent's payloads carry
  one. Claude's comes from a file beside its transcript or from the result of
  the call that launched it (agents/background-work.md).
- **A report names its worker in an object, and a start or an end writes a bare
  count beside it.** The hooks' helper link is shared between builds and points
  at whichever launched last, so an older helper that sends only the count must
  be read, and an older app that reads only the count must be served. Each count
  is read as an unnamed worker. A tool call writes none, or it would add a
  worker to the older app's roster.
- **An unnamed worker's end takes the last unnamed one that is asking, then the
  last that is not.** With no unnamed place left it takes the oldest that is not
  a background shell: one worker did end, and a place left over would hold the
  Done for the rest of the turn.
- **An unnamed worker's tool call takes the last unnamed place** rather than a
  new one, or the chip would count tool calls.
- **A second start under one id takes a second end**, or a Done would land while
  the second is still working. The chip counts workers, not places, so it says
  two where the list holds one.
- **A prompt raised under a shared id or place stands while another worker is on
  it**, as nothing says which of them a later report came from. Cost: a prompt
  the asking worker answered stays until its sibling's next report.
- **A start sent twice for one worker would hold its place until the turn
  ends.** No agent documents sending one.

## What the dot goes back to

- **A worker out is work**: a pane showing Done, or nothing, shows Working while
  any is out.
- **What the dot showed before is remembered, and the last worker out puts it
  back**, so a Done is announced once, at the end.
- **That needs the worker's start to have been seen.** One first heard of at a
  tool call after the Done was announced takes the dot back to Working and the
  Done is announced again, as nothing tells a late worker from a new one.
- **A Failed comes back unannounced and as old as it was**, as it was announced
  when it happened. Only a worker's prompt takes its place; a worker's work
  leaves it standing.
- **The agent's own Working takes the dot for itself**, so the last worker out
  leaves it Working, or a Done would fire mid-turn. This holds even where
  another worker's prompt has the dot.
- **A Done the agent's Stop owes is kept apart from what the dot showed.** Hooks
  are separate processes, so an event from before the Stop can land after it,
  and the agent's own Working would then throw the owed Done away.
- **A held Stop leaves a Failed alone**, or the failure would come back as a
  Done.

## A prompt a worker raised

- **Only whoever raised a prompt clears it**, the agent itself or one worker.
  With two workers out, the second's tool call would otherwise take the first's
  prompt off the dot while it is still on screen.
- **Claude's Notification of a prompt claims it only where nothing has.** Its
  payload never says which worker asked, and the silent PermissionRequest before
  it does. Claimed for the agent, a worker's prompt would leave the dot Waiting
  until the agent itself moved.
- **A worker ending with its prompt still up takes the prompt with it**, as the
  user denied it, and nothing after that would clear it.
- **The agent's Stop over a worker's prompt is held**, and the prompt stays
  until that worker moves or ends.
- **Cost: a prompt whose worker never calls a tool again and never ends holds
  the dot until the turn ends**, which nothing documented does.
- **A prompt belongs to a place in the roster, not to an id**, as every unnamed
  worker has the same empty id and one's end would answer them all.

## Each agent's spelling

- **Codex** spells the two events as Claude does, behind its own feature flag.
- **Gemini** names a subagent to its telemetry and never to a hook, so its rows
  show none.
- **Antigravity** names none to a hook either (agents/reports-and-hooks.md).

Copilot runs a subagent as a conversation of its own, with its own prompt, tool
calls and Stop, under its own conversation id and no worker id:

- **The pane keeps its own conversation's id, and a report under any other id is
  a worker's.** Read as the agent's, each worker's Stop would put the pane at
  Done mid-turn.
- **A worker's end also names the conversation it ran under.** A pane that heard
  a worker first takes that one as its own, rather than counting the parent as a
  worker until its Stop.
- **A Stop whose transcript path does not name its own conversation is a
  worker's**, as a worker's transcript is filed under its parent's id. The id
  may be anywhere in the path: if Copilot changes the layout, the cost is a Done
  mid-turn and never the loss of every Done.
- **A worker's start is not asked for.** It arrives in Copilot's other spelling,
  which names no id, so its end could not be matched. The worker joins the
  roster at its first event instead, and the chip shows no kind.
- **A new conversation that sends no session start reads as a worker until its
  Stop**, whose transcript says it is the pane's. Cost: none a user sees, as the
  pane shows Working for that turn either way.

OpenCode runs a subagent as a child session, whose end is not the pane's Done
([opencode-session-placement.md](opencode-session-placement.md)):

- **A parent's run starting says Working only where no prompt already has**, so
  a turn the prompt hook never saw still shows, and ends in a Done.
- **An ended child's id is kept**, so a second end or a late permission of its
  own is not read as the parent's.
- **A session the plugin never saw created is asked about**: a task resumed by
  its id reuses its session and publishes no creation, so its first message
  would read as the parent's prompt.

## A session starting

- **A session start over the agent's Working or Waiting moves nothing**, as one
  agent's prompt mode sends it after the first prompt. Over anything else it
  clears, as a fresh session should. With no turn under way, as after Claude's
  `/clear` with background work out, its conversation still becomes the pane's.
- **It does clear the Working the shell reported**, which stands from the moment
  the user types the agent's name. Otherwise an agent launched from a prompt
  would read Working until its first turn ended.
- **A `/clear` after an interrupted turn still clears**: Claude and Gemini send
  their session end before the start, and that always lands. Claude does the
  same for `/resume`. Read from claude 2.1.286 and gemini 0.46.0, not watched;
  Copilot's is unread.
- **Claude's session end for `/clear` keeps its background workers**: they carry
  on into the new session and report under its id. Dropped, a running agent
  would be off the chip until its next hook, two minutes in the probe on
  2.1.337. With work out the pane stays Working, and the start after it moves
  nothing.
- **A session start naming a worker reports nothing.** Claude 2.1.323 sends one
  when a worker compacts its context, and read as the agent's it would clear the
  pane and every worker mid-turn.

## The chip

- **The chip is gone with no worker out or failed**, as an empty chip would be
  one more badge on every row.
- **There is no chip on the worktree row**: that row already carries four
  badges, and the pane rows say which pane the workers are in.
- **Workers reported with only a directory show on no chip**, as there is no
  pane to put one on. They still hold the worktree's dot.
- **Hovering the chip lists the workers in a popover**, each with its name, its
  description where one is known and its time, and a worker's own workers
  indented under it. A large fan-out so costs the sidebar no rows and the board
  no height.
- **The list is up at once and stays 250 ms after the pointer leaves the chip
  and the list**, long enough to cross from one to the other. GPUI's own
  hoverable tooltip hides after a fixed 500 ms and stands at the pointer, so the
  popover is ours.
- **A list on hover, not rows under the tab**, where a fan-out would push the
  next project off screen, nor cards of their own, which would break one card
  per pane.
- **Cost: the list is never on screen unless the pointer is on the chip**, and a
  screen reader gets it as the chip's label rather than as rows.
