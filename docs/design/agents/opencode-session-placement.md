# Where an OpenCode session belongs

How the OpenCode plugin decides which sessions are this directory's, and which
are another session's children.

Five things can say where a session belongs:

- a **hook**, which fires only for this directory's sessions;
- a **move**, OpenCode's `session.moved` event;
- a **creation**, its `session.created` event;
- an **answer**, what the plugin gets when it asks OpenCode about a session (a
  "lookup");
- an **envelope**, the wrapper of any event, which may name a directory.

- **The plugin hears of every directory's sessions**, as OpenCode's background
  service runs them all on one event bus and each directory loads the plugin
  once. So each session has to be placed, here or elsewhere.
- **The plugin asks about a session no hook or creation has placed**, and
  remembers the answer: an envelope may name the directory, but a run's events
  did not in the probe. Read from the 2.1.4 binary and that probe, and not seen
  for a global plugin across two directories.
- **A hook or a move outranks a creation or an answer, and those outrank an
  envelope.** Between equals the newer wins. A location naming no directory says
  nothing.
- **An envelope naming another directory places a session without asking.** One
  naming this directory still asks, as only the answer says whether the session
  is a child.
- **Only the events the plugin reads wait for a lookup.** Every streamed part
  names its session too, and each would otherwise ask again where a lookup had
  failed.
- **A session the TUI moves to another worktree is placed by its new location**,
  or the old worktree's dot would show the new one's turns. It ends here with
  its children, and goes Idle.
- **A parent that moves away takes its children along**, whatever placed them.
  An answer asked for before the move cannot bring one back; a hook that fired
  after the move can. A hook counts from when it fired, not from when its turn
  in the queue came.
- **A session a hook named stays here whatever a late answer or its creation
  says**: hooks fire only for this directory's sessions, and otherwise its place
  would depend on whether the answer beat the time limit.
- **A session is a child wherever a creation or an answer names a parent**, even
  one the plugin does not know, as after a reload. The parent is then asked
  about, so a move of the top-level session takes the whole line.
- **A child of a session here is here whatever its own location says**: a
  resumed child's answer may name no directory, and by location alone it would
  be taken for a session of its own.
- **A child the roster forgot rejoins it when it is resumed**, from what the
  plugin remembers of it. Otherwise its run would read as the parent's turn and
  announce Done.
- **Each session's events wait only for that session's lookup**, which has no
  time limit. With one queue for the whole bus, a parent's Done could wait on
  another directory's lookup and land after the next prompt's Working.
- **A hook waits at most a second for a lookup**, so OpenCode's prompt or tool
  call is not held up, and an answer landing later still counts. Hooks and
  events share the session's queue, so an event during a hook's lookup is
  reported after the hook's Working.
- **An answer that comes after the child's run has ended adds the child to the
  roster already ended.** Added as started, it would be out in every later Done.
  Where the parent is Done as well it is added silently, or the worktree would
  go back to Working with no Stop to come.
- **A prompt such a child raised as its own session is raised again as the
  worker's**, or the reply would leave the agent's prompt standing. If another
  session here is asking too, the agent's prompt stays, as all sessions share
  it.
- **A session leaving here takes every session under it off the roster and files
  them elsewhere with it**, whether a move, an answer or an envelope said so.
  Left filed here, its children would rejoin the old worktree's roster or stay
  out in a Done for good. Only a change between here and elsewhere does this,
  not a move between two other directories.
- **A session that turns out to be a child forgets its own reports**, or it
  would send a stray Idle long after its parent moved away.
- **The top-level session is worked out at each use**, never stored, as a parent
  can be learned after its child.
- **The plugin remembers 1024 sessions here and 1024 elsewhere**, as the service
  runs for days, and other directories' sessions never push out this one's. One
  forgotten costs a lookup. It remembers the last report of 512 sessions, and 64
  ended children.

## Reviewed and left as is

- **A lookup that never settles holds its session's queue for good.** With a
  time limit a slow lookup would drop its session, and a `session.get` that
  never settles is a wedged service.
- **A prompt reports a new turn once its lookup's second runs out**, even where
  the late answer would show a resumed child: OpenCode's hooks must not wait,
  and the answer still puts the child back. Until then the child reports as its
  own session and shares the agent's one prompt on the dot, so its Working can
  answer another session's prompt. A prompt per session would be a redesign, not
  a fix. A hook that stops waiting returns before its report, which can then
  land after another session's event.
- **The plugin compares directories as OpenCode spells them**: the plugin's
  location and a session's come from the same server, and the probe saw one
  spelling. Resolving links on every event costs a call each.
- **A late event for a child forgotten past the 64 ended starts it again**: its
  lookup names a parent, as a resumed child's does, and only its own next run
  would end it. It takes 64 ended children and then a stray event, or a move
  away and back, which drops the ended children.
- **A child located here whose parent is another directory's joins this
  roster**: a session located here is this directory's by the plugin's own rule,
  and nothing shows OpenCode placing a child apart from its parent.
- **A child created under an ended child is placed here.** Whether OpenCode
  creates one is unread. The app draws a worker whose parent is not out at the
  top, and the ended child's next run puts it back on the roster.
- **A session no answer can place is asked about at each event**: every session
  the probe saw carried a location, and one whose lookup failed would otherwise
  be dropped for good.
- **A grandchild whose parent was forgotten counts under that parent**, so
  outside the service a Done leaves it out. It takes 64 ended children and a
  late event or resume of the grandchild.
- **Two functions find the sessions under one**: the tracker looks through the
  roster and placement through the records, each its own store, by one
  `ancestorsOf`. The top-level session comes out the same either way.
- **A child the TUI moves by itself is ignored by `onMoved`**, and a later move
  of it can send a stale Idle: nothing shows OpenCode moving a child apart from
  its parent.
- **A move here asks again about every session an envelope filed elsewhere**,
  one lookup each on its next event: an envelope names no parent, so any of them
  may have come with the move, and moves are rare.
- **After a move here mid-turn, a Done can leave out a running child** until the
  child's next event rejoins it, and a grandchild for as long as its parent
  stays off the roster. Rejoining every re-filed session at the move would mark
  ones that ended long ago as started. A forgotten session filed back here by a
  hook also leaves its moved children elsewhere, which needs OpenCode to change
  a session's place without `session.moved`.
- **A child's run end is read from `reported`.** If more than 512 other sessions
  report while its lookup is out, or a permission reply follows an interrupt,
  its late answer starts a worker that never ends. The first is a wedged
  service, and nothing shows the second.
- **`recordedDescendants` beside the roster's own list**: the roster passes a
  forgotten ended parent's children up, and the records forget at 1024, so
  neither store alone names every session leaving. A move merges both.
- **`relocate` scans every record**, up to 2048, to find one session's children.
  Moves are rare, and an index kept on every write costs more than the scan.
- **A child leaving after its parent's Done listed a grandchild sends no Idle**:
  the grandchild's end report then waits on a parent turn that may not come
  here. It needs an envelope naming another directory for a child here, and
  whether the child's woken run wakes its parent is unread.
- **The 65 ended children in
  `a_child_the_roster_forgot_sends_no_idle_when_it_leaves_with_a_worker_under_it`
  stay**, though they change no report: they reach the path where a guard that
  asked the roster, not the child's recorded parent, would send the Idle.
- **A session a hook named is asked about once**, however that lookup ends: a
  resumed child whose one lookup fails reports as its own session for good.
  Asking again on each hook costs a lookup per tool call, for a failure nothing
  shows.

### Asked both ways

- **When a parent the plugin never saw moves away, its child here leaves with
  it.** After a reload, a parent of this directory looks the same as another
  directory's parent moving between two others. OpenCode runs a child in its
  parent's worktree, so the first is the likely one.
- **An envelope naming another directory places a session unasked**, rather than
  asking so that a resumed child located elsewhere can join its parent here.
  Asking would cost every directory's copy of the plugin a lookup per foreign
  session. A child whose creation is seen is placed by its parent, so only one
  resumed with its creation unseen is missed.
- **An answer naming another directory outweighs an envelope naming this one**,
  even where the answer names a subdirectory: the answer is the session's own
  location, and a session in a subdirectory has its own copy of the plugin
  there.
