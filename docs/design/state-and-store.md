# Persisted state

## Loading and repair

- **Persisted state is repaired, never trusted.** Starting empty and then saving
  would delete the user's sidebar to get past a bug of ours.
- **Projects are strict where other collections are lossy.** A project is the
  one thing git cannot give back, so a project that does not decode fails the
  file, while an unknown pane kind from a newer build costs only its tab.
- **How a field is decoded says what a wrong type costs.** A plain one fails the
  file, which is what moves it aside rather than saving an empty workspace over
  it. A `tolerant` one costs that value alone, for what this build may not
  understand, such as an enum case a newer build named.
- **A number or a key a hand edit spells oddly costs nothing**: `60.0` reads as
  60, of a key written twice the first stands, and one comma may follow the last
  entry of a list or an object. A committed `.multishell.json`, a review file
  and a theme file are read the same way.
- **A volume that refuses a Mac's full flush gets a plain `fsync`**, as some
  network shares do, or nothing would be saved there.
- **References between types are repaired on load**, as per-field defaults do
  not reach them. Cost: a hand edit that breaks a reference is tidied quietly.
- **Duplicates are dropped after dangling references are, not before.** The
  first entry wins, so with a tab id written twice, once naming a worktree that
  has gone, the other order would keep the dead copy and lose the live one.
- **Invariants are tested at random, with seeds.** Example tests pin the cases
  someone thought of; a seed found that a worktree a refresh had just removed
  could be selected. Cost: a failing seed has to be replayed.
- **The load forgets a retired agent's id**, or every run would raise an install
  alert for an agent the app does not offer. Cost: the next save drops the id.
- **A renamed field keeps the key it was saved under**, as the preferred shell
  keeps `defaultShell`: a new key reads every earlier file as missing it, and
  the default replaces the user's choice.
- **A launch selects nothing**, whatever was selected at the last quit:
  otherwise that worktree's tabs would open with the window, starting shells and
  resuming agents nobody had asked for yet. Its tabs stay saved and open with
  the first click.

## A file that cannot be read

- **It is moved aside and named in the alert.** Unreadable and undecodable take
  one path, so a root-owned file after a restore under `sudo` is moved too. The
  move is what frees the path: an atomic write renames on the directory's
  permission, not the file's, so without it the first autosave would replace the
  user's projects with an empty workspace.
- **A folder that cannot be searched counts as holding the file**; only the
  system's "no such file" says there is none. Read as no state, the first save
  after a fix would write an empty workspace over it.
- **Where even the move fails, saving is off until the file is gone**, silently,
  the failed load having already said so. If the user moves it away, this
  session saves again. Cost: a file made readable mid-run is not read until
  relaunch.

### A linked file

- **A linked state file is saved through the link**, as an agent's settings file
  is, or the write would put a plain file where a dotfiles repository's link
  was. A repository's `.multishell.json` is not: a committed link would let
  Export write over whatever file it names.
- **A linked file that cannot be read is copied aside, not moved**, and saving
  goes on through the link. Moving it would rename the link itself, and the next
  save leave a plain file at the path.
- **A link whose target is away is said so and saved through by nothing**, or
  the app would start empty and its first save write that over where the link
  points, on a volume not yet mounted. A link at a folder on the path counts
  too, as where the state folder is linked into a dotfiles repository. A target
  gone after launch stops saves until it is back.

## Saving

- **Saves run off the main thread.** Encoding and writing there would hold the
  window for every divider drag, tab move and rename on a network home
  directory. Cost: a failed save is reported a moment after the change.
- **A save waits for 300 ms with no change**, so a burst is one write: without
  it a split dragged in 60 steps writes the whole file 60 times, 983 KB. Trust
  answers and removals wait too, as only a launch reads the file.
- **Cost: a crash, or a kill that skips the quit, loses the last burst.** A
  trust question is then asked again, trust just taken back still stands, a
  removed project is back, and git's list drops a removed worktree.
- **A snapshot older than the last landed is dropped** rather than written over
  newer state. Only the write is under the lock, as a write stalled on a volume
  would otherwise hold the window.
- **A save that fails is alerted once until one lands**: every burst of changes
  saves, so each would raise it again. One at quit is only logged, no window
  being left.

## What is kept out of the file

- **Runtime state.** A shell title would schedule several saves a prompt for a
  string a relaunched tab replaces at once. Cost: a saved tab shows its starting
  title until its shell speaks.
- **A plain shell's title is saved empty**, put in words when drawn: saved as
  the word, a tab would keep the old language's after a change of language where
  its shell, such as nu, never sets a title.
- **What a repository's own file says.** A restored copy of it would trust a
  file nobody has read, so this run's read of it is kept apart from the project.
- **Everything about the debug tools**, the toggle included. A sample a second
  in the store would schedule a save a second; debug-tools.md says why the
  toggle ends with its launch.

## One running copy

- **One copy of a build runs at a time.** Two would both autosave, and whichever
  wrote last would decide what the next launch opened, losing every tab and
  project added in the other.
- **A second launch asks the running copy over its socket to come forward, then
  quits**, before it reads or writes any state. The socket is per build variant,
  and a debug build's per worktree too, so a debug build beside the installed
  app is not a second copy.
- **Where the running copy gives no answer in 5 s, the second opens, says so in
  an alert and saves nothing**: the socket's held lock says another copy runs.
  It reads no review comments, as a file that will not read would be moved
  aside. It starts no shell, as its tabs' reports would reach the running copy's
  socket, and leaves that copy's banners and links to its helper up. Two copies
  launched within the same moment both find nobody, and the later one alerts.
- **A debug build keeps its own state file and socket**
  (develop/state-on-disk.md), so a debug run beside the installed app never
  writes over its workspace. Only the themes folder is shared.

## The store

- **`WorkspaceStore` only grows**: the workspace is private to it, so every
  change is another method there.
- **A project is a value**, because saves and git work take it off the main
  thread, so a copy is only as fresh as the render that made it. Whatever holds
  one past its render, a click's closure, a fetch across the network or the
  write-back of a read taken before awaiting git, looks the record up by id.

### A path two projects list

- **It keeps its row, tabs, name and port block until the last of them drops
  it.** Paths are ids, so a repository copied with `cp -R`, or moved and added
  again beside its dimmed self, lists the same linked worktrees, and removing
  either project would otherwise take the other's state too.
- **The load keeps one row per project and path**, not one per path, or a
  relaunch would undo the rule above: the surviving project dropping the path
  before the other's list landed would take its tabs, sessions, name and block.
- **Each of its panes has one card on the Agents Dashboard**, named for the
  first project, or the Dock's badge would count the pane twice.
- **Each row's menu acts for its own project**: its repository, hooks, base,
  agent and services. Taken for the first project's, Remove Worktree on a copy's
  row would trash the original's checkout and delete its branch. On its own the
  copy is refused, as the folder's `.git` names the original (removing.md). The
  detail header and a card act for the first project, as they show no row.
- **With one of the two removed, the row's commits ahead and behind are counted
  from the remaining project's default branch.**
