# Hooks and file lists

A hook is a script a project runs before or after a worktree is created or
removed. A file list copies or links files into a new worktree.

## How a hook runs

- **A hook is a shell script with its context in environment variables**, so
  nothing needs quoting. Only a pre hook can refuse.
- **The shell that starts it is login and interactive**, so the rc files set the
  environment: the bare PATH of an app opened from Finder fails `npm install` on
  Homebrew or a version manager. csh and tcsh are interactive alone, as they
  refuse `-l` beside `-c`. Cost: startup time, stderr noise under `-i`, no
  `.login` for csh.
- **It is the shell the project's panes start** (settings/window-and-pages.md),
  so a hook finds the PATH they do, or the login shell once that one is
  uninstalled. With `$SHELL` unset it is zsh on a Mac and bash on Linux, as a
  terminal's is.
- **The script itself is sh, which that shell `exec`s**, so a hook reads alike
  under every login shell, zsh's unmatched glob does not end it, and `set -e`
  stops it at the first failing line. Its text is passed in an environment
  variable: csh takes no newline inside quotes, and an interactive csh expands a
  `!` in them. A `cd` back to its directory comes first, as an rc file may leave
  the shell anywhere. Cost: only exported variables reach it, so an rc file's
  functions and aliases, `nvm use` among them, do not.
- **A shell that would refuse the flags, nu or xonsh, is passed over for
  `/bin/sh` alone**, with no rc files. So is a `$SHELL` since removed, which
  would run no hook, find no PATH and end every tab's command. Settings still
  names the shell `$SHELL` does.
- **No history file.** An interactive shell takes an inherited `HISTFILE` for
  its own: bash truncates a zsh user's history to its rc file's size, and ksh
  rewrites it in its format, a few bytes long. So hooks and the login capture
  run with it empty, and an rc file naming the shell's own still names it.
- **It runs in the worktree only where one exists at its stage**, otherwise in
  the repository, as it would fail at its `cd` into a missing directory.
- **`MULTISHELL_BRANCH` is the whole commit where the worktree is on no
  branch**, not the short one an action gets: a script acts on it, and a short
  one can come to name two commits.
- **`MULTISHELL_PORT` is unset after the rc files where the worktree has no
  block**, so neither the app's environment nor an rc file gives a port it has
  not. A set port is not held against the rc files the same way: that would
  carry it as shell text, which no value ever is (agents/launch-arguments.md).

## What the user sees of one

- **It runs in the pane, not a modal**, which would hold the window. A failed
  one holds its worktree until Dismiss. Pre-create has no worktree yet, so it
  runs under the sheet, whose Cancel stops it.
- **A create asked for over the control socket has no sheet**, so the
  `multishell` command that asked stands in for Cancel: its exit, Ctrl-C
  included, stops the pre-create.
- **A failure shows each stream only from a marker line on**, which the script
  prints to both after its `cd`, or the rc files' noise, a greeting on stdout or
  a warning on stderr, would lead the message. A script that ends at its `cd`
  shows all of it. Cost: stdout comes first, the two streams being read apart,
  so their order against each other is lost.
- **How a hook ended follows what it printed**, its exit status or the timeout
  it ran past. The daemon sends the two apart, as the app words an ending in the
  user's language.
- **A post-delete hook the user stops is still reported**, with what it printed,
  as one that failed is. The worktree is gone, and the branch they asked to
  delete was kept, which nothing else would say. A pre-delete hook stopped says
  nothing, the row still being there.
- **A stage that fails once its worktree is gone says nothing.** Where the
  folder was removed outside the app before its hook started, an alert would be
  about a worktree the user removed on purpose.
- **Gone means git does not list it**, the row dropping at the next refresh. A
  folder deleted without git stays listed as prunable, so a stage failing in it
  says so on its pane.

## Stopping one

- **The daemon sends SIGHUP to the process group, then SIGKILL 3 s on.**
  Interactive shells ignore SIGTERM, and a shell with no terminal does not pass
  SIGHUP on. The group's SIGKILL comes after the grace even where the shell
  ended sooner, and is held back only where a process holds the shell's pid
  again, as the pid is free for reuse once the shell is reaped.
- **That process's age alone does not decide it**: a hook's HUP trap can start a
  child, as young as a stranger's. Cost: a stranger's group whose own leader has
  already exited is killed, which needs a pid wrap inside the three-second
  grace.

## File lists

- **Files come from a list, not a hook.** Copying `.env` in is the post-create
  hook nearly everyone would write, at the cost of a login shell and a timeout.
- **Lists run between `git worktree add` and the hook**, so the first terminal
  finds the files. Nothing is placed over what git checked out.
- **There are two lists**: copy for a file of the worktree's own, symlink for
  the repository's, which is what `node_modules` wants.
- **A link is absolute.** A relative one points at where the worktree sits
  today.
- **A pattern reaches a leading dot only where spelled**, or `*` would take
  `.git`.
- **Blank lines and `#` lines are dropped**, the grammar of `/etc/shells`, so
  one reader serves both. Cost: a name starting with `#` is reached only by a
  pattern, `?` in place of the `#`.
- **Lists and hook are one pane operation in stages**, so one Cancel ends the
  lot once the file or piece in flight is done. The half copied is taken away,
  after a Cancel or a file it could not read, or it would read as placed and
  nothing be placed over it. There is no timeout: a list is no shell to hang,
  and a large one takes as long as its files.

### What an entry may name

- **A repository's list waits for the same yes its hooks wait for**
  (settings/values-and-trust.md): it reads the reader's checkout, git-ignored
  files included.
- **A repository's list is held to the checkout twice, and an entry past it is
  refused.** First as text, so `~/x` or a `..` that climbs out is refused rather
  than skipped for not existing. Then against the disk as each entry is placed,
  every folder on the way. A refused entry fails the list, so the post-create
  hook does not run.
- **A symlink a repository's list names is judged by where it leads**, since a
  copy takes the link rather than following it: one leading out is refused, one
  staying inside is placed. One inside a listed directory is kept, git having
  checked it out anyway.
- **A user's entry naming somewhere else is named, not refused**: `~/x`,
  `$HOME/x` or `../x` places nothing, and once the rest are placed an alert
  lists them and the post-create hook still runs. Said nowhere, the entry would
  read as working; refused, one typo would cost the hook.
- **Where a later list fails, those entries are named in its failure**, not in
  an alert of their own, as only one alert shows. A Cancel still names them, the
  typo being no less one for the stop.

## Copying on a Mac

- **A copied directory is APFS clones**, 1.3 s against 12.9 s walked file by
  file for a 60,304-entry `node_modules`. Blocks are shared until written. The
  walk is their fallback, on another volume, a disk not APFS, or something
  unreadable, which the walk names.
- **A clone is all or nothing**, per `man 2 clonefile`, so a failed one leaves
  nothing for the walk to trip over.
- **A large one is cloned in pieces of up to 2,000 entries, never whole.** Until
  a clone ends, any create, rename or delete on the same volume waits, in every
  app, so one clone stalls the whole Mac. On 61,000 entries in small packages
  pieces cut the longest wait from 500 ms to about 15 ms, 68 ms in one run of
  the app. Cost: 80 ms on a 500 ms clone there, about 190 ms on 650 ms for a
  build folder, comparing best runs. The copy is also not the folder at one
  instant, so an entry deleted between listing and copying is passed over.
- **Two pieces are cloned at a time.** One alone is slower, and three starve
  other writers for 360 ms and up, much as the whole clone does.
- **A folder with over 2,000 files of its own still goes as one clone**: files
  cloned singly cost about ten times as much. Cost: a wait of up to 340 ms was
  seen on a build folder whose largest such folder holds 5,770. So does one
  holding a socket or a FIFO, which `clonefile` takes only inside a folder.
- **Cancel lands between pieces**, and what was cloned is taken away, read-only
  folders made writable and locked files unlocked first, by `/usr/bin/chflags`.
  One small enough for a single clone is kept, as any file in flight is.
- **`clonefile` is used over the `copyfile(3)` its man page asks for on a
  directory.** `COPYFILE_RECURSIVE | COPYFILE_CLONE` clones file by file and
  took 12.3 s on the same `node_modules`, no faster than the walk. The tree is
  one the user listed inside their repository, never a system folder.
- **A clone drops a nested file's ACL**, with or without `CLONE_ACL`. Checking
  for one would cost the walk's time.

## Copying anywhere

- **On Linux a folder is walked, each file cloned where the disk can**, as Btrfs
  and XFS can. No Linux file system clones an ordinary folder, so the pieces
  above are walked four at a time: 0.39 s against 1.05 s by one walk for 66,000
  entries on ext4. Eight were no faster, two took nearly twice as long as four
  there, and another program's writes waited 5 ms at most. Cost: a folder with
  over 2,000 files of its own, or a socket or a FIFO, is one walk. Cancel ends
  it at the next entry.
- **A copied file keeps its times and extended attributes**, or a copied build
  folder would look newer than the sources git has just checked out, and `make`
  would keep the other branch's output. `fs::copy` leaves both behind on Linux,
  so it is not used there.
- **A listed folder that holds the new worktree is copied without it**, as
  `.claude` does with worktrees kept in `.claude/worktrees`. `clonefile` refuses
  a folder copied into itself, and a walk would copy its own copy until the path
  grew too long. Every folder on the way down to the worktree is taken entry by
  entry, whatever its size; the rest is copied as usual.
- **A folder made by hand is 0700 until its files are in**: made with the
  default mode, a private folder's files would be open to other accounts for as
  long as the copy took. Its extended attributes, times and mode go on last,
  deepest first, so a 0555 folder still takes its children. Cost: its Finder
  flags, hidden or locked, are not carried.
- **A folder swapped for a link once listed is copied as the link**, or a
  repository's list could be led out of the checkout. Cost: only the folder
  itself is checked, not one above it swapped at that moment.
- **A socket or a FIFO in a walked folder is made anew, never opened**: opening
  a FIFO waits for a writer, where Cancel cannot reach. Cost: a walk on a Mac
  refuses both, no safe call there making either, and any walk refuses a device.

## Typing one

- **A hook, a file list and a merge message are typed into this app's own text
  field, which swaps no character**: a system one can turn `"` and `--` into
  curly quotes and a dash, which breaks the script.

## Reviewed and left as is

- **A list entry with a combining mark straight after `*` or `?` is copied as a
  literal path**: matching composes names first, so such a pattern would match
  no composed name either way.
