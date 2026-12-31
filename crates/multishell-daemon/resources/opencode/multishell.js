// Written by Multishell so its tabs can show what a session is doing.
// Remove it from Settings > Agents, or delete this file.
import { spawn } from "node:child_process"
import { homedir } from "node:os"

const helper = {{helper}}
const latestMap = (limit, forget = () => {}) => {
  const values = new Map()
  const add = (id, value) => {
    values.delete(id)
    values.set(id, value)
    if (values.size <= limit) return
    const oldest = values.keys().next().value
    values.delete(oldest)
    forget(oldest)
  }
  return {
    add,
    has: (id) => values.has(id),
    get: (id) => values.get(id),
    delete: (id) => values.delete(id),
    entries: () => [...values],
  }
}
const ancestorsOf = (id, parentOf) => {
  const line = []
  const seen = new Set([id])
  for (let parent = parentOf(id); parent && !seen.has(parent); parent = parentOf(parent)) {
    seen.add(parent)
    line.push(parent)
  }
  return line
}
const topLevelOf = (id, parentOf) => ancestorsOf(id, parentOf).pop() || id
const within = (promise) => new Promise((resolve) => {
  const timer = setTimeout(() => resolve(null), {{wait_bound_milliseconds}})
  if (timer.unref) timer.unref()
  const settle = (value) => { clearTimeout(timer); resolve(value) }
  promise.then(settle, () => settle(null))
})
// The background service runs every tab's sessions. Under it the helper
// finds the app's socket itself and marks the worktree by its directory.
const runsUnderTheService = process.argv.includes("--service")
if (runsUnderTheService) {
  for (const name of [{{pane_variables}}]) delete process.env[name]
}

// One helper at a time, each once the last has exited: started together
// they land in either order.
const reporter = () => {
  const pending = []
  let sending = false
  const isQuietWorking = (args) => {
    if (args[1] !== "running" || args.includes("--new-turn")) return false
    const phase = args.indexOf("--subagent-phase")
    return phase < 0 || args[phase + 1] === "working"
  }
  const pump = () => {
    const args = pending.shift()
    sending = args !== undefined
    if (!sending) return
    let finished = false
    const next = () => {
      if (finished) return
      finished = true
      clearTimeout(timer)
      pump()
    }
    // A helper that never exits holds the rest no longer than this.
    const timer = setTimeout(next, 2000)
    if (timer.unref) timer.unref()
    try {
      const options = { stdio: "ignore", detached: true }
      const child = spawn(helper, args, options)
      child.on("error", next)
      child.on("exit", next)
      child.unref()
    } catch { next() }
  }
  return (args) => {
    // One already queued, with only quiet Workings behind it, says what this would.
    if (isQuietWorking(args)) {
      const key = args.join("\0")
      for (let index = pending.length - 1; index >= 0 && isQuietWorking(pending[index]); index -= 1) {
        if (pending[index].join("\0") === key) return
      }
    }
    pending.push(args)
    if (!sending) pump()
  }
}
// What this directory's sessions are doing, from plain calls the hooks and
// events make, sent through `send`.
const tracker = ({ cwd, send }) => {
  // A subagent is a child session, so its events are told by its id.
  // What each runs as is kept from its creation.
  const workers = new Map()
  // `session` is the session a Done is its own for, which lists its own out.
  const report = (state, message, entry, newTurn, session) => {
    const args = ["state", state, "--agent", "{{agent}}"]
    if (cwd) args.push("--cwd", cwd)
    if (message) args.push("--message", message)
    if (newTurn) args.push("--new-turn", "true")
    // A child ending wakes the parent for a turn, so its Done says what is
    // still out; a report can overtake another, and the list outranks them.
    if (!entry && state === "done") args.push("--resumes", "true", "--out", out(session).join(","))
    if (entry) {
      args.push("--subagent", entry.id, "--subagent-phase", entry.phase)
      if (entry.type) args.push("--subagent-type", entry.type)
      if (entry.parent) args.push("--subagent-parent", entry.parent)
    }
    send(args)
  }
  // The sessions that have reported here and their last state and message, which a
  // move away must end, a run's start reads and a late answer making one a child reads.
  const reported = latestMap({{reported_session_limit}})
  const runEndStates = { succeeded: "done", failed: "error", stopped: "idle" }
  const reportOwn = (id, state, message, newTurn) => {
    if (id) reported.add(id, { state, message })
    report(state, message, undefined, newTurn, id)
  }
  const isAnySessionAsking = () => reported.entries().some(([, own]) => own.state === "attention")
  const lastOwnState = (id) => {
    const own = reported.get(id)
    return own && own.state
  }
  // A session's workers still running, its children's children among them. Under
  // the service every session reports to one worktree roster, so a Done lists all.
  const out = (session) =>
    [...workers]
      .filter(([id, entry]) => !entry.hasEnded && (runsUnderTheService || topLevelSessionOf(id) === session))
      .map(([id]) => id)
  const worker = (id, phase) => {
    const entry = workers.get(id)
    if (!entry || entry.hasEnded) return undefined
    return { id, phase, type: entry.type, parent: parentWorkerID(entry.parentID) }
  }
  // An ended child's id is kept, so its late event is not read as the parent's; one
  // forgotten leaves the roster unless run again, its children passed to its parent.
  const ended = latestMap({{ended_child_limit}}, (id) => {
    const entry = workers.get(id)
    if (!entry || !entry.hasEnded) return
    workers.delete(id)
    for (const child of workers.values()) if (child.parentID === id) child.parentID = entry.parentID
  })
  // A child of a child is listed under it; a child of this session is not.
  const parentWorkerID = (parentID) => (workers.has(parentID) ? parentID : undefined)
  const endsRun = (state) => Object.values(runEndStates).includes(state)
  // A child created here, or one a lookup found that its creation did not
  // announce, as a task resumed by its id reuses its session.
  const onChild = (id, parentID, type) => {
    if (!parentID || workers.has(id)) return
    const own = reported.get(id) || {}
    workers.set(id, { type, parentID })
    reported.delete(id)
    const sessionState = lastOwnState(topLevelSessionOf(id))
    // Its run's end, read as its own before an answer past the bound: a session's
    // turn still running is woken by it, a session already Done has had it.
    if (endsRun(own.state) && endsRun(sessionState)) return markEnded(id)
    // A prompt it raised as its own moves to the worker; another still asking keeps
    // the agent's prompt up, as every session's own share it.
    if (own.state === "attention" && !isAnySessionAsking()) report("running")
    report("running", undefined, worker(id, "started"))
    if (endsRun(own.state)) endChild(id)
    else if (own.state === "attention") report("attention", own.message, worker(id, "working"))
  }
  // The session's own report, or a live child's; an ended child's says nothing.
  const reportFor = (id, state, message, newTurn) => {
    if (!workers.has(id)) return reportOwn(id, state, message, newTurn)
    const entry = worker(id, "working")
    if (entry) report(state, message, entry)
  }
  // A child's end, as many ways as OpenCode spells one. It wakes the parent,
  // whom OpenCode tells, a cancelled one too, so no end says it wakes nobody.
  const endChild = (id) => {
    if (reportEnd(id)) markEnded(id)
  }
  const reportEnd = (id) => {
    const entry = worker(id, "ended")
    if (entry) report("running", undefined, entry)
    return !!entry
  }
  const markEnded = (id) => {
    workers.get(id).hasEnded = true
    ended.add(id)
  }
  // A parent's prompt starts a turn, OpenCode sending none over a child's end,
  // and one naming no session starts none; a child's is its work.
  const onPrompt = (id) => reportFor(id, "running", undefined, !!id)
  // No prompt hook stands for the turn a child's end wakes, so its start
  // says Working where the prompt has not.
  const onRunStarted = (id) => {
    if (workers.has(id)) {
      workers.get(id).hasEnded = false
      reportFor(id, "running")
    } else if (lastOwnState(id) !== "running") reportOwn(id, "running")
  }
  // A run's end: a child's is its worker's end, however the run ended.
  const runEnded = (state) => (id, message) => {
    if (workers.has(id)) endChild(id)
    else reportOwn(id, state, message)
  }
  const parentOf = (id) => (workers.has(id) ? workers.get(id).parentID : undefined)
  const topLevelSessionOf = (id) => topLevelOf(id, parentOf)
  const descendantsOf = (id) => [...workers.keys()].filter((child) => ancestorsOf(child, parentOf).includes(id))
  // A session moved to another worktree ends here, however it last stood, and it
  // leaves the roster with its descendants, by the roster or `recordedDescendants`.
  const onMovedAway = (id, hasParent, recordedDescendants) => {
    const recordedOnRoster = recordedDescendants.filter((session) => workers.has(session))
    const leaving = new Set([...descendantsOf(id), ...recordedOnRoster])
    // A top-level session unseen here reported nothing, but the end of any session
    // under it woke its turn; one with a parent woke only its parent's.
    const needsIdle = reported.has(id) || (!hasParent && leaving.size > 0)
    // Dropped outright, a leaving session takes no place among the ended.
    for (const session of [...leaving, id]) {
      reportEnd(session)
      workers.delete(session)
      ended.delete(session)
    }
    reported.delete(id)
    if (needsIdle) report("idle")
  }
  // A child's permission is a prompt of that worker's.
  const onAsked = (id, text) => reportFor(id, "attention", text)
  return {
    isWorker: (id) => workers.has(id),
    hasReported: (id) => reported.has(id),
    parentOf,
    onChild,
    onPrompt,
    onTool: (id) => reportFor(id, "running"),
    onRunStarted,
    onSucceeded: runEnded(runEndStates.succeeded),
    onFailed: runEnded(runEndStates.failed),
    onStopped: runEnded(runEndStates.stopped),
    onAsked,
    onMovedAway,
    onReplied: (id) => reportFor(id, "running"),
  }
}
// Hooks fire only for this directory's sessions, but the service's bus carries every
// directory's and each loads the plugin.
const directorySessions = ({ directory, get, track }) => {
  // How far each source's word on a session's place goes: a hook or a move is this moment's,
  // the newer winning; an envelope is the least.
  const rank = { envelope: 0, creation: 1, answer: 1, hook: 2, move: 2 }
  // Each session's place, the source that set it and when, its parent and agent,
  // bounded per place so other directories' sessions never push out this one's.
  const records = { here: latestMap({{placement_limit}}), elsewhere: latestMap({{placement_limit}}) }
  const recordOf = (id) => records.here.get(id) || records.elsewhere.get(id)
  const keep = (id, record) => {
    records[record.place === "here" ? "elsewhere" : "here"].delete(id)
    records[record.place].add(id, record)
  }
  const allRecords = () => [...records.here.entries(), ...records.elsewhere.entries()]
  const isHere = (info) => !!(info && info.location && info.location.directory === directory)
  const namesDirectory = (info) => !!(info && info.location && info.location.directory)
  const placeByLocation = (info) => (isHere(info) ? "here" : namesDirectory(info) ? "elsewhere" : undefined)
  const parentOf = (id) => {
    const record = recordOf(id)
    return (record && record.parentID) || track.parentOf(id)
  }
  const descendantsOf = (id) => allRecords().filter(([other]) => ancestorsOf(other, parentOf).includes(id))
  // A session the TUI moved away takes its whole line, though an answer filed the
  // one between.
  const isLineMovedAway = (parentID) =>
    [parentID, ...ancestorsOf(parentID, parentOf)].some((ancestor) => {
      const record = recordOf(ancestor)
      return !!record && record.source === "move" && record.place === "elsewhere"
    })
  // Where a creation or an answer puts a session: a child goes where its parent
  // is, and with a session the TUI moved away; anything else by its own location.
  const placeOf = (info) => {
    if (!info) return undefined
    const parent = info.parentID && recordOf(info.parentID)
    if (info.parentID && track.isWorker(info.parentID)) return "here"
    if (parent && parent.place === "here") return "here"
    if (info.parentID && isLineMovedAway(info.parentID)) return "elsewhere"
    return placeByLocation(info)
  }
  // A parent moved away after a session was placed takes it along, whatever
  // placed it, as its answer naming that parent may land after the move.
  const parentMovedAwaySince = (parentID, record) => {
    const parent = parentID && recordOf(parentID)
    return !!(parent && parent.source === "move" && parent.place === "elsewhere" && parent.at > record.at)
  }
  let clock = 0
  let arrivedHereAt = 0
  // A source's word, where nothing ranked above it has spoken, nor a move since
  // `saidAt`; a parent named by any source makes a session placed here a child.
  const file = (id, source, place, info, saidAt) => {
    const current = recordOf(id)
    const parentID = (info && info.parentID) || (current && current.parentID)
    const isKept = !!current && rank[current.source] > rank[source] && !parentMovedAwaySince(parentID, current)
    const isOutdated = saidAt !== undefined && parentMovedAwaySince(parentID, { at: saidAt })
    // A word naming no place leaves the record's place, source and time as they were.
    const hasSaid = !!place && !isKept && !isOutdated
    const where = hasSaid ? place : current && current.place
    if (!id || !where) return
    const agent = (info && info.agent) || (current && current.agent)
    keep(id, hasSaid ? { place: where, source, parentID, agent, at: ++clock } : { ...current, parentID, agent })
    if (where === "here" && parentID) track.onChild(id, parentID, agent)
    // A parent unknown here is asked about, so its own line, and a move of it, is known.
    if (where === "here" && parentID && !recordOf(parentID) && !track.isWorker(parentID)) lookUp(parentID)
    const relocates = hasSaid && changesPlace(id, current, source, where)
    if (relocates) relocate(id, where, source)
    // Any arrival here, and a move here whatever the record said, may bring a session
    // an envelope filed elsewhere, as an envelope names no parent.
    if (where === "here" && (relocates || source === "move")) arrivedHereAt = clock
  }
  // With no record, a move takes the sessions under it along; any other word does so
  // only when it files one that reported here elsewhere, as a first sight moves none.
  const changesPlace = (id, current, source, place) => {
    if (current) return current.place !== place
    return source === "move" || (place === "elsewhere" && track.hasReported(id))
  }
  // A session leaving or arriving takes every session under it along, on the word
  // that moved it, so a word that outranks that one can move them back.
  const relocate = (id, place, source) => {
    const descendants = descendantsOf(id)
    for (const [descendant, record] of descendants) {
      keep(descendant, { ...record, place, source, at: ++clock })
    }
    if (place !== "elsewhere") return
    track.onMovedAway(id, !!parentOf(id), descendants.map(([descendant]) => descendant))
  }
  // One lookup in flight per session. A task resumed by its id reuses its
  // session and announces nothing, so an answer naming a parent starts a child.
  const lookups = new Map()
  const lookUp = (id) => {
    if (!lookups.has(id)) {
      const answer = Promise.resolve()
        .then(() => get({ sessionID: id }))
        .then((info) => {
          if (info) file(id, "answer", placeOf(info), info)
          return info || null
        }, () => null)
        .finally(() => lookups.delete(id))
      lookups.set(id, answer)
    }
    return lookups.get(id)
  }
  const isPlacedHere = (id) => {
    const record = recordOf(id)
    return !!(record && record.place === "here")
  }
  // A child the roster forgot rejoins it from its record.
  const rejoinRoster = (id) => {
    const record = recordOf(id)
    if (record && record.parentID) track.onChild(id, record.parentID, record.agent)
  }
  // A session a hook names is here as of `firedAt`, so an event during its lookup is
  // read as its own; the answer, even after the bound, makes a child of it.
  const onNamed = async (id, firedAt) => {
    if (!id || track.isWorker(id)) return true
    const wasPlacedHere = isPlacedHere(id)
    file(id, "hook", "here", undefined, firedAt)
    if (!wasPlacedHere) await within(lookUp(id))
    return isPlacedHere(id) || track.isWorker(id)
  }
  // An envelope filed it and now names the other side, as after its parent's move.
  const envelopeDisagrees = (record, envelopeDirectory) => {
    if (record.source !== "envelope" || !envelopeDirectory) return false
    return (envelopeDirectory === directory) !== (record.place === "here")
  }
  // An envelope filed it elsewhere before its parent may have come back here.
  const isFiledBeforeAnArrival = (record) =>
    !!record && record.source === "envelope" && record.place === "elsewhere" && record.at < arrivedHereAt
  // An envelope naming this directory counts last, below the answer.
  const askWhere = async (id, envelopeDirectory) => {
    const info = await lookUp(id)
    if (envelopeDirectory) file(id, "envelope", envelopeDirectory === directory ? "here" : "elsewhere", info)
  }
  // An event's session, by its record, else an envelope naming another directory,
  // else an unbounded lookup, an envelope naming this one counting last.
  const locate = async (id, envelope) => {
    // A hook's lookup still out may yet make a child of it, so its answer comes
    // first, for a second: read before it, a child's end was the parent's Done.
    if (lookups.has(id)) await within(lookups.get(id))
    const record = recordOf(id)
    if (!record && track.isWorker(id)) return true
    const envelopeDirectory = envelope && envelope.directory
    if (isFiledBeforeAnArrival(record)) await askWhere(id, envelopeDirectory)
    else if (!record || envelopeDisagrees(record, envelopeDirectory)) {
      if (envelopeDirectory && envelopeDirectory !== directory) file(id, "envelope", "elsewhere")
      else await askWhere(id, envelopeDirectory)
    }
    if (!isPlacedHere(id)) return false
    rejoinRoster(id)
    return true
  }
  const onCreated = (data) => file(data.sessionID, "creation", placeOf(data), data)
  // The TUI moves a session to another worktree, which its new location says,
  // and every session under it goes with it.
  const onMoved = (data) => {
    const id = data.sessionID
    if (!id || track.isWorker(id)) return
    const place = placeByLocation(data)
    if (place) file(id, "move", place)
  }
  return { now: () => clock, onNamed, locate, onCreated, onMoved }
}
// What is being asked for: the action and what it would touch.
const permissionText = (data) => {
  const resources = Array.isArray(data.resources) ? data.resources.join(" ") : data.resources
  const action = typeof data.action === "string" ? data.action : undefined
  return [action, resources].filter(Boolean).join(" ") || undefined
}

// A hook that throws fails the user's prompt or tool call, so none may.
const quietly = (body) => async (input) => {
  try { await body(input || {}) } catch {}
}

const setup = async ({ location, session, tool, event }) => {
  // Not the project's directory, which for a linked worktree may be the
  // main checkout; the app finds the worktree holding this one.
  const directory = location.directory
  const track = tracker({ cwd: directory, send: reporter() })
  const sessions = directorySessions({ directory, get: (query) => session.get(query), track })
  // A superseded run's prompt carries on in the next, and a shutdown is the
  // service going, whose pid the app sees gone.
  const interrupted = (id, data) => {
    if (data.reason === "user") track.onStopped(id)
    else if (data.reason === "inactivity") track.onFailed(id)
  }
  const handlers = new Map([
    ["session.execution.started", (id) => track.onRunStarted(id)],
    ["session.execution.succeeded", (id) => track.onSucceeded(id)],
    ["session.execution.failed", (id, data) => track.onFailed(id, data.error && data.error.message)],
    ["session.execution.interrupted", interrupted],
    ["permission.asked", (id, data) => track.onAsked(id, permissionText(data))],
    ["permission.replied", (id) => track.onReplied(id)],
  ])
  const onEvent = async ({ type, data, location: envelope }) => {
    if (type === "session.created") return sessions.onCreated(data)
    if (type === "session.moved") return sessions.onMoved(data)
    const id = data.sessionID
    if (id && (await sessions.locate(id, envelope))) handlers.get(type)(id, data)
  }
  // Each session's hooks and events in the order they came, and none held
  // behind another session's lookup.
  const chains = new Map()
  const enqueue = (id, work) => {
    const handled = (chains.get(id) || Promise.resolve()).then(work).catch(() => {})
    chains.set(id, handled)
    handled.then(() => { if (chains.get(id) === handled) chains.delete(id) })
    return handled
  }
  // Streamed parts and the rest read nothing, so they queue nothing either.
  const placing = new Set(["session.created", "session.moved"])
  const dispatch = (item) => {
    if (!item.data || !(placing.has(item.type) || handlers.has(item.type))) return
    enqueue(item.data.sessionID, () => onEvent(item))
  }
  // Subscribed before the hooks, as the bus replays nothing.
  const controller = new AbortController()
  const stream = event.subscribe({ signal: controller.signal })
  ;(async () => {
    try {
      for await (const item of stream) {
        if (controller.signal.aborted) break
        dispatch(item || {})
      }
    } catch {}
  })()
  // Through a promise, so a registration that throws at once is a rejection too.
  const register = (domain, name, body) => Promise.resolve().then(() => domain.hook(name, quietly(body)))
  // Waited for at most a second, so the report keeps its place among the
  // other sessions' and no slow lookup holds OpenCode's prompt or tool call.
  const hooked = (report) => async ({ sessionID }) => {
    const firedAt = sessions.now()
    await within(enqueue(sessionID, async () => {
      if (await sessions.onNamed(sessionID, firedAt)) report(sessionID)
    }))
  }
  const settled = await Promise.allSettled([
    register(session, "prompt", hooked(track.onPrompt)),
    register(tool, "execute.before", hooked(track.onTool)),
  ])
  const cleanup = () => {
    controller.abort()
    for (const registration of settled) {
      try { if (registration.value && registration.value.dispose) registration.value.dispose() } catch {}
    }
  }
  // OpenCode counts a setup that throws as a failed plugin, so nothing of
  // it may go on reading the bus.
  const failure = settled.find((registration) => registration.status === "rejected")
  if (failure) {
    cleanup()
    throw failure.reason
  }
  return cleanup
}
export default { id: "multishell", setup }
