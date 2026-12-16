# Persisted state

- **Persisted state is repaired, never trusted.** Starting empty and then saving
  deletes the user's sidebar to fix a bug of ours.
- **Projects are strict where other collections are lossy.** A project is the
  one thing git cannot give back, and one unknown pane kind from a newer build
  would otherwise cost every project.
- **A field's decode verb says what a wrong type costs.** The strict one fails
  the file, which is what moves it aside rather than saving an empty workspace
  over it; the tolerant one costs that value alone, for what this build may not
  understand, such as an enum case a newer build named. A verb rather than
  `try?` or a label, either easy to miss on a wrapped line.
- **References between types are repaired on load**, per-field defaults not
  reaching them. Cost: a hand edit that breaks a reference is tidied quietly.
- **Runtime state stays out of the file.** A shell title would schedule several
  saves a prompt for a string a relaunched tab replaces at once. Cost: a saved
  tab shows its starting title until its shell speaks.
- **Invariants are tested at random, with seeds.** Example tests pin the cases
  someone thought of; selecting a worktree a refresh had just removed was found
  by a seed. Cost: a failing seed has to be replayed.
- **A state file that cannot be read is moved aside.** Unreadable and
  undecodable take one path, so a root-owned file after a restore under `sudo`
  is moved and named in the alert. A folder that cannot be searched counts as
  holding the file, only `stat`'s "no such file" as not: `fileExists` read it as
  no state, and the first save after a fix wrote an empty workspace over it.
- **The move is what frees the path to be written.** An atomic write renames on
  the directory's permission, not the file's, so without the move the first
  autosave replaces the user's projects with an empty workspace.
- **Where even the move fails, saving is off until the file is gone**, silently,
  the failed load having already said so. One the user moves away lets this
  session save again. Cost: a file made readable mid-run is not read until
  relaunch.
- **A linked state file is saved through the link**, as an agent's settings file
  is: the atomic write put a plain file where a dotfiles repo's link was, and
  the repo's copy went stale. A repository's `.multishell.json` is not: a
  committed link would let Export write over whatever file it names.
- **A linked file that cannot be read is copied aside, not moved**, and saving
  goes on through the link. Moving it renamed the link itself, and the next save
  left a plain file at the path and the repo's copy broken.
- **A link whose target is away is said so and saved through by nothing**: the
  app started empty unasked, and its first save wrote that over where the link
  points, a volume not yet mounted included. A link at a folder on the path
  counts: the state folder linked into a dotfiles repo hid itself from a check
  of the file alone. A target gone after launch stops saves until it is back, as
  the write remade its folder where the repo had been.
- **Duplicates are dropped after the prune, not before.** First entry wins, so a
  tab id written twice, once naming a worktree that has gone, kept the dead copy
  and lost the live one to the dangling prune.
- **A project is a value, so a copy is only as fresh as the render that made
  it.** It stays a value because saves and git work take it off the main actor,
  where a class would share mutable state.
- **So resolve per render and never store one.** Whatever holds one past its
  render, a binding's closure, a button action, a fetch across the network or
  the write-back of a read taken before awaiting git, looks the record up by id.
  The model accessors trust what they are handed rather than paying a lookup per
  row.
- **`ProjectTests` is the guard.** `Project` hand-writes its coding keys, `==`
  and `hash` to keep this run's read of a repo's file out of all three, so a
  field added later would be silently unsaved.
- **Saves land off the main actor.** Encoding and writing on it held the window
  for every divider drag, tab move and rename on a network home directory. Cost:
  a failed save is reported a moment after the change.
- **And in order.** A snapshot older than the last landed is dropped rather than
  written over newer state. Only the write is under the lock, as a write stalled
  on a volume would otherwise hold the window. Quit writes on the calling thread
  through the same lock, so it lands after whatever was in flight.
- **One copy of a build runs at a time.** Two copies both autosaved, and
  whichever wrote last decided what the next launch opened, losing every tab and
  project added in the other.
- **A second launch asks the running copy over its socket to come forward, then
  quits**, before it reads or writes any state. Where the running copy gives no
  answer in 5 s, as one older than the request does not, the second opens, says
  so in an alert and saves nothing: the socket's held lock tells it. It reads no
  review comments, as a file that will not read would be moved aside.
  Two copies launched within the same moment both find nobody, and the later one
  alerts.
  The socket is per build variant, and a debug build's per worktree too, so a
  debug build beside the installed app is not a second copy.
- **A second copy starts no shell**, as its tabs' reports would reach the running
  copy's socket, and leaves that copy's banners and links to its helper up.
- **A save that fails is alerted once until one lands**: every change saves, so
  each would raise it again. One at quit is only logged, no window being left.
- **A debug build keeps its own state file and socket**
  (develop/state-on-disk.md), so a debug run beside the installed app never
  writes over its workspace. The themes folder and the hooks' helper link are
  shared, a debug launch pointing that link at its own helper.
- **`WorkspaceStore` only grows**: `private(set) var workspace` keeps every
  writer inside it, so each new mutation is another method there.
- **A plain shell's title is saved empty**, put in words when drawn: saved as
  the word, a nu tab kept the old language's after a change, nu never retitling.
  Cost: a build before this one draws such a tab untitled until its shell names
  it.
- **The load forgets a retired agent's id**: kept, it raised an install alert at
  every run for an agent the app no longer offers. Cost: the next save drops the
  id, so an older build that still has the agent opens those tabs as shells.
- **A renamed field keeps the key it was saved under**, as the preferred shell
  keeps `defaultShell`: a new key reads every earlier file as missing it, and
  the default replaces the user's choice. `WorkspaceTests` counts `Workspace`'s
  keys against its fields, so a field left out of the coding keys fails there
  rather than going unsaved.
- **Debug tools keep nothing in the workspace**, the toggle included. A sample a
  second in the store would schedule a save a second; debug-tools.md says why
  the toggle ends with its launch.
- **A path two projects list keeps its row, tabs, name and block until the last
  of them drops it.** Paths are ids, so a repository copied with `cp -R`, or
  moved and added again beside its dimmed self, lists the same linked worktrees,
  and removing either project took the other's state too.
- **The load keeps one row per project and path**, not one per path: that undid
  the rule above after a relaunch, and the surviving project dropping the path
  before the other's list landed took its tabs, sessions, name and block.
- **A launch selects nothing**, whatever was selected at the last quit: the
  worktree's tabs opened with the window, starting shells and resuming agents
  nobody had asked for yet. Its tabs stay saved and open with the first click.
