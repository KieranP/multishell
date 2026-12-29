# The Files panel

What the panel lists and why each went the way it did.

- **A panel beside the tab area, not a cover over it nor a list beside a diff.**
  A 400 pt diff was too cramped, and a cover hid the agent being reviewed.
- **Uncommitted changes, and since the base branch**: see
  files/modified-and-branch.md.
- **The panel lists every file, and git says how each looks**, what it ignores
  greyed, in Files alone. A folder git ignores whole is one entry, so
  `node_modules` costs a row, listed from disk one level at a time as it opens.
  Cost: an empty folder is not listed, git never naming one.
- **What git ignores is listed with the rest, in the same read**, capped at
  50,000 entries with no footer saying so past it. A write there moves no
  status, so an install or a build writing constantly lists nothing again.
- **An open ignored folder follows its files**, it alone read again, one level,
  at a file tab's pace. Cost: an ignored file or folder new outside the open
  ones waits for the next listing.
- **On a Mac a change is matched to a path in one spelling**, composed. git
  prints `é` as one character and the disk may hold it as two, and a path under
  an opened ignored folder can be part each.
- **The index, not `ls-files --cached --others`.** The second walks the tree
  again, 198 ms on Linux's 96,000 files against 27 ms, and prints untracked
  paths first, so a cap would let `node_modules` push tracked files out. Capped
  at 200,000 tracked paths, the footer saying so past it.
- **A file replaced by a folder of its name lists both rows** until the change
  is committed. Held as one entry, the file's row and its diff would go, and its
  change would mark the folder.
- **New files are counted whole and drawn up to 50,000.** A cap on what is
  counted would make the panel disagree with the badge; drawing is the cost.
- **One per-file list feeds the badge, its tooltip, the removal dialog, the
  command line and the panel**, for every worktree, so no two can disagree;
  worktrees/line-count-badge.md has the read.
- **Glyph tabs named in a tooltip, not a lettered toggle**, "M 4" not saying
  what it was. Changes is a document with a diff: a branch glyph beside the pull
  request's arrow read as two of the same. The tooltip is drawn in the theme. No
  count on the switch, the footer carrying it.
- **Files or Changes is one choice for every worktree, kept with the settings**
  under the `all` and `modified` keys earlier builds wrote, so an older build
  still reads it. The command line says `files` and `git`, `modified` being a
  scope.
- **A zero side of a file's count is left out**, `+21 −0` on a new file reading
  as noise. The sidebar badge and the footer keep both, a badge changing shape
  having read as broken.
- **The filter folds as the sidebar's does**, matched as UTF-8 over paths folded
  and composed once: `contains` took 181 to 263 ms over 200,000 paths, a byte
  search 7 to 11.
- **The panel is one switch for the window, kept across launches, and its width
  is per machine.** A panel shut at every launch would read as forgotten.
- **Double-clicking either edge fits its column to its rows**, measured off
  screen, since a lazy list holds only those on screen: every sidebar row, and
  the panel's 64 longest by characters, as it can list thousands. A services'
  page wraps rather than truncates, so there it goes back to the first width.
- **Each side takes at most half the room it shares with the tabs**, never less
  than its minimum. A fixed 560 pt cap cut a deep path's fit; with none, a fit
  to a 1000 pt path and then a narrower window left the tabs 50 pt. Both widths
  are solved together so the layout and `multishell window` agree.
- **A click on a row's git badge opens the panel on Changes under Modified**,
  its filter cleared, what the badge counts.
- **Open in Editor and Reveal are offered only for a file on this machine**, as
  no app here can open a remote host's path.
- **The change letter of the lit row takes the panel's own background**, as its
  shade is lost against the selection's.
- **A name too long for its row is cut in the middle**, keeping its extension,
  and a filtered file's folder at its start, keeping the folder nearest it.
- **No drag out of the panel**, an app drag staying in its window
  (tabs-and-groups/groups-and-dragging.md); a file URL would let Finder move the
  file.
- **The paths, the changes and their counts come in one reply**, so the tree and
  the footer never disagree. A change while a list is read lets it land and
  lists again after ten times what it cost, so files that keep changing neither
  hold a slow list back nor have two read at once.
- **Each status read carries two marks, one for Modified and one for Branch, and
  the list is read again when its own moves**, not when a count does: a renamed
  new file or a dropped commit leaves every count standing, and so may an edit
  under Branch. What each mark hashes follows from that: `HEAD`'s commit, the
  changed paths with their lines and the new files' names for Modified, the
  base's commit and each changed file's size and date for Branch.
- **The two marks cost one `lstat` a changed file**, the rest being in what the
  status read already has. A tree nobody wrote to, and a fetch that moves only
  the arrows, read no list, which is 0.42 s of git on 96,000 files, 0.15 of it
  for what git ignores. Cost: a `git sparse-checkout set` on a clean tree moves
  neither mark.
- **Each page's tree is kept while the paths it lists stand**, and the rows are
  worked out from it, so a new count, an opened folder or a filter builds none.
  At 200,000 paths a build takes about 100 ms, the rows of a few open folders
  0.1 ms and a filter 5 to 18 ms.
- **A tree of 20,000 paths or more is built off the main thread**, one at a
  time, with the last one's rows drawn meanwhile. A smaller one takes under
  10 ms and is built in the draw, as an empty panel would flash otherwise. A
  request from the command line builds it at once whatever its size, since the
  reply lists the paths there now.
- **Only the panel's own worktree keeps its listing, and only while Files or
  Changes shows**, that of the Linux kernel and its tree holding about 80 MB;
  coming back reads it again, from its top. What was opened, filtered and
  searched stays for the run. Cost: with another page up or the panel shut, the
  quick switcher asks git for its files.
- **A submodule's folder opens as a repository of its own**, and so does a
  nested clone, since the worktree's git lists the folder and nothing in it. Its
  rows are marked with its own changes on Files alone: they stay out of the
  worktree's Changes list, its footer and its folders' dots, which are what the
  worktree would commit. One nobody has initialised lists empty: `git -C` there
  runs against the parent, so the folder must be git's top for it. An opened one
  is read again at every change told inside it, as the worktree's git prints one
  status for it whatever moves there after its first edit. A new list of the
  worktree reads it only where that is still owed or the last read failed, as
  each costs five git runs, or where the app lists a worktree at or above it, as
  a change there is told to that worktree alone. Where git no longer finds a
  repository in the folder, the worktree's own would answer for it, so that read
  counts as failed and the files last read stay.
- **A file a sparse checkout leaves off disk lists greyed and does not open**,
  there being nothing on disk to show. A page's link and `tabs open-file` refuse
  it too, though both open a deleted file as git last had it.
- **The pages are glyphs on the panel's header, which reaches the window's
  top**, as Orca draws them, so the worktree's header ends at the panel's edge
  and at the narrowest loses its names before its actions menu.
- **A file taken out of the index but left on disk counts both its entries** in
  the list, as the badge does, while its tab draws it as the new file it is: the
  row says `+2 −2` where the tab says `+2`.
- **Review's glyph carries a dot while a comment waits, not a count**, as the
  switch carries none (files/review-comments.md).
- **Show Hidden Files is one global switch, on by default**, because the panel
  listed ignored files before the switch existed. Hidden means what git ignores.
- **The tree builds without recursion**, a trie of the paths walked with a
  stack: a call per path part overflows a small thread's stack at about 1,400
  parts, and Linux allows a path that deep.
- **In an ignored folder, a link is a folder only where it leads to one inside
  the worktree**, and a folder reached through one leading out lists nothing:
  listed as a folder, a link out showed another directory's names. A link inside
  stays one, as pnpm's `node_modules` is made of them.
- **A changed file's row ends in the letter the All changes tab gives it**
  (owner's choice, 2026-11-29). By its counts alone a new file reads `+1` as an
  edited one does. The letter is last on the row, so the letters line up down
  the list.
- **The footer says changed files, not modified ones**, an untracked file being
  neither. Resting on a page's foot shows all of it, since a narrow panel cuts
  it.
- **Every column's foot is one line at one height**: a name that wrapped to two
  lines moved the panel's bottom edge between pages.
- **No page carries a title of its own**, the glyph tabs naming it (owner's
  choice, 2026-11-29).
- **The View menu's panel items take Ctrl+Alt with a letter on Linux**, where
  Ctrl+Shift+letter belongs to the terminal. On macOS Close Find is
  Cmd+Option+F, as Files Pane has Cmd+Shift+F. While the panel is shut, the
  worktree's header carries its toggle, bar under a stage, where the panel
  cannot show.
- **Changes alone carries a ± button for the All changes tab**, the tab showing
  changes alone.

## Reviewed and left as is

Raised by reviews and settled; a review need not raise these again.

- **`files list` can say it is not reading while git's status is still owed**: a
  script that writes a file and asks at once gets the rows from before, until
  the daemon's status lands. Only the daemon knows a read is owed, so the panel
  cannot say; `worktrees show` runs git on every call.
- **`files expand`, `collapse` and `filter` work out the rows twice**, once to
  find the folder or under the old filter, once to answer. The two are of
  different panel states, the second the one the reply lists. The tree under
  both is one.
- **The panel's page named "mode" in code** (2026-11-04 review): the type is
  `FilesPanelMode`, the UI and these docs say page. Renaming the type would
  touch the persisted `filesPanelMode` key and the command line's setting name.
