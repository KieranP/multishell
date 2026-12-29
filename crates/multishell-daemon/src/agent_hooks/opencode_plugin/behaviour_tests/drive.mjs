// Runs the plugin's `setup` against a fake context: hooks are kept to be called,
// and the bus queues each event, the next step waiting one turn of the loop.
import { readFileSync } from "node:fs"

// Each input comes in a file: a thousand steps outgrow one argument on Linux.
const read = (path) => JSON.parse(readFileSync(path, "utf8"))

// A step may run the plugin as the background service does, before it loads.
const flags = read(process.argv[4])
if (flags.service) process.argv.push("serve", "--service")
const firstTab = {
  MULTISHELL_PANE_ID: "TAB", MULTISHELL_TAB_ID: "FIRST TAB", MULTISHELL_WORKTREE_ID: "w-1",
  MULTISHELL_WORKTREE_PATH: "/first/tab/worktree", MULTISHELL_PORT: "3000",
  MULTISHELL_BRANCH: "feat-a", MULTISHELL_TASK: "the first tab's task",
  MULTISHELL_SOCKET: "/first/tab/multishell.sock", MULTISHELL_APP_PID: "1",
}
Object.assign(process.env, firstTab)
const { default: plugin } = await import("./multishell.js")

// The plugin's one-second bound fires at once, after its second under `realBounds`,
// or never under `heldBounds`, holding node open while it runs.
const timeout = globalThis.setTimeout
globalThis.setTimeout = (callback, delay) => {
  if (delay !== {{wait_bound_milliseconds}}) return timeout(callback, delay)
  if (flags.heldBounds) return { unref: () => {} }
  const timer = timeout(callback, flags.realBounds ? delay : 0)
  timer.unref = () => timer
  return timer
}
const sessions = read(process.argv[3])
const info = (id) => {
  const known = sessions[id]
  if (!known) return undefined
  if (known.unplaced) return { ...known, location: {} }
  return { ...known, location: { directory: known.directory || "/w" } }
}
// A `late` answer waits for the step that lets it land.
let lookups = 0
const lateAnswers = []
const get = async ({ sessionID }) => {
  lookups += 1
  const known = sessions[sessionID]
  if (known && known.throws) throw new Error("unreachable")
  if (known && known.hangs) return new Promise(() => {})
  if (known && known.late) return new Promise((resolve) => lateAnswers.push(() => resolve(info(sessionID))))
  return info(sessionID)
}
const hooks = {}
const registered = (name, callback) => {
  hooks[name] = callback
  return { dispose: () => {} }
}
const hook = flags.toolHookThrows
  ? (name, callback) => {
    if (name === "execute.before") throw new Error("unknown hook")
    return Promise.resolve(registered(name, callback))
  }
  : async (name, callback) => {
    if (flags.toolHookRejects && name === "execute.before") throw new Error("renamed")
    return registered(name, callback)
  }
// As OpenCode's: an event waits for the plugin to ask for it, and nothing
// waits for the plugin to finish with one.
const queued = []
let deliver
let busSignal
const bus = {
  [Symbol.asyncIterator]() { return this },
  next() {
    if (busSignal && busSignal.aborted) return Promise.resolve({ done: true, value: undefined })
    if (queued.length > 0) return Promise.resolve({ value: queued.shift(), done: false })
    return new Promise((resolve) => { deliver = resolve })
  },
  async return() { return { done: true, value: undefined } },
}
const tick = () => new Promise((resolve) => timeout(resolve, 0))
const publish = async (event) => {
  if (deliver) {
    const next = deliver
    deliver = undefined
    next({ value: event, done: false })
  } else queued.push(event)
  await tick()
}
// After the bounds already begun have run out, so the answer lands late.
const answerLateLookups = async () => {
  await tick()
  for (const answer of lateAnswers.splice(0)) answer()
  await tick()
}
let cleanup
try {
  cleanup = await plugin.setup({
    location: { directory: "/w", project: { directory: "/main-checkout" } },
    session: { hook, get },
    tool: { hook },
    event: { subscribe: ({ signal }) => { busSignal = signal; return bus } },
  })
} catch {}
for (const step of read(process.argv[2])) {
  if (step.hook === "answerLateLookups") await answerLateLookups()
  else if (step.hook === "event") await publish(step.event)
  else if (step.isUnawaited) hooks[step.hook](step.input)
  else {
    await hooks[step.hook](step.input)
    await tick()
  }
}
await tick()
await globalThis.releaseHelpers()
if (cleanup) await cleanup()
process.stdout.write(JSON.stringify({ lookups }) + "\n")
const paneVariables = Object.keys(firstTab).filter((name) => process.env[name] === firstTab[name])
process.stdout.write(JSON.stringify({ paneVariables }) + "\n")
