# Hooks and file lists

- **A hook is a shell script, context in env vars**, so nothing needs quoting.
  Only a pre hook can refuse.
- **Login and interactive**, or interactive alone for csh and tcsh, which refuse
  `-l` beside `-c`, so the rc files set the environment: a Finder-launched app's
  bare PATH fails `npm install` on Homebrew or a version manager. With `$SHELL`
  unset it is zsh, as a terminal's is. Cost: startup time, stderr noise under
  `-i`, no `.login` for csh.
- **The script is sh, which that shell `exec`s**, the text passed in an env var:
  csh takes no newline inside quotes, and an interactive csh expands a `!` in
  them. So a hook reads alike under every login shell, zsh's unmatched glob no
  longer ends it, and `set -e` stops it at the first failing line where fish and
  csh had none. A `cd` back to its directory comes first, as an rc file may
  leave the shell anywhere. Cost: only exported variables reach it; an rc file's
  functions and aliases, `nvm use` among them, do not. A shell that would refuse
  the flags, nu or xonsh, is passed over for `/bin/sh` alone, with no rc files.
- **No history file.** An interactive shell takes an inherited `HISTFILE` for
  its own: bash truncated a zsh user's history to its rc file's size, and ksh
  rewrote it in its format, a few bytes long. So hooks and the login capture run
  with it empty, and an rc file naming the shell's own still names it.
- **It runs in the pane, not a modal**, which would hold the window. A failed
  one holds its worktree until Dismiss. Pre-create has no worktree yet, so it
  runs under the sheet, whose Cancel stops it.
- **A create asked for over the control socket has no sheet**, so the
  `multishell` command that asked stands in for Cancel: its exit, Ctrl-C
  included, stops the pre-create.
- **Stopped through ProcessStopper**: SIGHUP to the process group then SIGKILL.
  Interactive shells ignore SIGTERM, and a shell with no terminal does not pass
  SIGHUP on. The SIGKILL is held back only where the group's leader started
  after the hangup, the pid being free for reuse once the group empties.
- **Age alone does not decide it**: a hook's HUP trap can start a child, as
  young as a stranger's. Cost: a stranger's group whose own leader has already
  exited is killed, which needs a pid wrap inside the three-second grace.
- **Files come from a list, not a hook.** Copying `.env` in was the post-create
  hook nearly everyone wrote, at the cost of a login shell and a timeout.
- **Lists run between `git worktree add` and the hook**, so the first terminal
  finds the files. Nothing is placed over what git checked out.
- **Two lists**: copy for a file of the worktree's own, symlink for the repo's,
  which is what `node_modules` wants.
- **A link is absolute.** A relative one points at where the worktree sits
  today.
- **A pattern reaches a leading dot only where spelled**, or `*` would take
  `.git`.
- **A repo's list waits for the same yes its hooks wait for** (settings.md): it
  reads the reader's checkout, git-ignored files included.
- **A repo's list is held to the checkout twice and refused past it.** Lexically
  first, so `~/x` or a `..` that climbs out is refused rather than skipped for
  not existing; then against the disk, every folder on the way.
- **A symlink a repo's list names is judged by where it leads**, since
  `copyItem` copies the link rather than following it: one leading out is
  refused, one staying inside is placed. One inside a listed directory is kept,
  git having checked it out anyway.
- **A user's entry naming somewhere else is named, not refused**: `~/x`,
  `$HOME/x` or `../x` places nothing, and once the rest are placed an alert
  lists them and the post-create hook still runs. Silent, the entry read as
  working; refused, one typo cost the hook.
- **Where a later list fails, they are named in its failure**, not in an alert
  of their own: there is one alert, and the failure's took it. A Cancel still
  names them, the typo being no less one for the stop.
- **Lists and hook are one pane operation in stages**, so one Cancel ends the
  lot once the file in flight is done. The half copied is taken away, after a
  Cancel or a file it could not read, or it reads as placed and nothing places
  over it. No timeout: a list is no shell to wedge, and a large one takes as
  long as its files.
- **A hook runs in the worktree only where one exists at its stage**, since in a
  missing directory it fails at its `cd`; otherwise it runs in the repository.
- **A list drops blank lines and `#` lines**, the grammar of `/etc/shells`, so
  one reader serves both. Cost: a name starting with `#` is reached only by a
  pattern, `?` in place of the `#`.
- **A failure shows each stream only from a marker line on**, which the script
  prints to both after its `cd`, or the rc files' noise, a greeting on stdout or
  a warning on stderr, would lead the message. A script that ends at its `cd`
  shows all of it. Cost: stdout comes first, the two streams being read apart,
  so their order against each other is lost.
- **A stage that fails once its worktree is gone says nothing.** Removed outside
  the app before its hook started, the hook fails to enter the folder, and an
  alert would arrive about a worktree the user removed on purpose.
- **Gone means git no longer lists it**, the row dropping at the next refresh. A
  folder deleted without git stays listed as prunable, so a stage failing in it
  says so on its pane.
- **`MULTISHELL_PORT` is unset after the rc files where the worktree has no
  block**, in the script's prologue, so neither the app's environment nor an rc
  file gives a port it has not. A set port is not pinned the same way: the
  prologue would carry it as shell text, which no value ever is
  (agents/launch-arguments.md).
- **A copied directory is APFS clones** (`clonefile`), the walk only their
  fallback: another volume, a disk not APFS, or something unreadable, where the
  walk names the failure. A 60,304-entry `node_modules` took 12.9s walked and
  1.3s cloned. Blocks are shared until written.
- **A clone is all or nothing**, per `man 2 clonefile`, so a failed one leaves
  nothing for the walk to trip over.
- **A large one is cloned in pieces of up to 2,000 entries, never whole.** Until
  a clone ends, any create, rename or delete on the same volume waits, in every
  app, so the Mac stuttered for as long as the one clone took. On 61,000 entries
  in small packages the longest wait went from 500 ms to about 15 ms, 68 ms in
  one run of the app. Cost: 80 ms on a 500 ms clone there, about 190 ms on 650
  ms for a `.build`, comparing best runs.
- **Two pieces are cloned at a time.** One alone is slower, and three starved
  other writers for 360 ms and up, much as the whole clone does.
- **A folder with over 2,000 files of its own still goes as one clone**: files
  cloned singly cost about ten times as much. Cost: a wait of up to 340 ms was
  seen on a `.build`, whose largest such folder holds 5,770. So does one holding
  a socket or a pipe, which `clonefile` takes only inside a folder.
- **A listed folder that holds the new worktree is not split**, or its pieces
  would include what was being written.
- **An entry deleted between listing and cloning is passed over**, as one clone
  begun a moment later would not have had it. Cost of pieces: the copy is not
  the folder at one instant.
- **A folder made by hand is 0700 until its files are in**, the walk's too: made
  with the default mode, a private folder's files were open to other accounts
  for as long as the copy took.
- **A folder swapped for a link once listed is copied as the link**, or a
  repository's list could be led out of the checkout. Cost: only the folder
  itself is checked, not one above it swapped at that moment.
- **Cancel lands between pieces**, and what was cloned is taken away, read-only
  folders made writable and locked files unlocked first. One small enough for a
  single clone is kept, as any file in flight is.
- **`clonefile` over the `copyfile(3)` its man page asks for on a directory.**
  `COPYFILE_RECURSIVE | COPYFILE_CLONE` clones file by file and took 12.3s on
  the same `node_modules`, no faster than the walk. The tree is one the user
  listed inside their repository, never a system folder.
- **A clone drops a nested file's ACL**, with or without `CLONE_ACL`, where the
  walk's `copyItem` kept it. Checking for one would cost the walk's time, and
  the walk already dropped a folder's.
- **A hook, a file list and a merge message are typed into a plain `NSTextView`,
  not SwiftUI's `TextEditor`**: that one turned `"` and `--` into curly quotes
  and a dash as they were typed, which broke the script, and has no switch for
  it; the app's Edit menu drops the Substitutions menu that would.

## Reviewed and left as is

- **A list entry with a combining mark straight after `*` or `?` is copied as a
  literal path** (2026-11-12): matching composes names first, so such a pattern
  would match no composed name either way.
