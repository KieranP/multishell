// Helpers exit only once every step has run, so what the plugin queues behind the
// first does not hang on a race. The plugin spawns the next from an exit's callback.
let started = 0
let exited = 0
let released = false
let drained
const held = []
const settle = () => { if (drained && exited === started) drained() }
globalThis.releaseHelpers = () => new Promise((resolve) => {
  released = true
  drained = resolve
  for (const exit of held.splice(0)) exit()
  settle()
})
export const spawn = (command, args, options) => {
  const id = ++started
  process.stdout.write(JSON.stringify(args) + "\n")
  const { MULTISHELL_PANE_ID, MULTISHELL_WORKTREE_PATH, MULTISHELL_SOCKET, MULTISHELL_APP_PID } =
    (options && options.env) || process.env
  const handed = {
    session: MULTISHELL_PANE_ID || null, worktree: MULTISHELL_WORKTREE_PATH || null,
    socket: MULTISHELL_SOCKET || null, app: MULTISHELL_APP_PID || null,
  }
  process.stdout.write(JSON.stringify(handed) + "\n")
  const exits = []
  const exit = () => setTimeout(() => {
    process.stdout.write(JSON.stringify({ exited: id }) + "\n")
    exited += 1
    for (const callback of exits) callback(0)
    settle()
  }, 1)
  if (released) exit()
  else held.push(exit)
  return { on: (event, callback) => { if (event === "exit") exits.push(callback) }, unref: () => {} }
}
