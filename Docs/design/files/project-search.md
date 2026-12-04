# Project search

The Files panel's Search page, issue #52. Why each part went the way it did.
Newest at the bottom.

- **A page in the Files panel, between Files and Changes (owner's pick), not a
  sheet or the quick switcher.** A match opens its file tab and the list stays
  beside it, as Changes does for a diff. Cmd+Shift+S, beside Files, Changes and
  Review, and a toggle like them; opening it asks for the field. The glyph, the
  View menu and the Shortcuts list put it in that order.
- **`git grep`, not ripgrep.** On this repository, warm, 0.14 s against 0.23 s
  for about 11,550 matches, with no 5 MB binary to bundle and sign. It searches
  the files the panel lists, the index plus `--untracked`, through every ignore
  source git reads, where ripgrep's own `.gitignore` reading could differ.
- **Files git ignores are left out, behind a seam.** The results take file hits
  from an `AsyncThrowingStream` and put each file in path order, whatever sent
  it. Ignored files would be a second stream walking the ignored folders the
  panel already lists from disk, merged into the same results; nothing in the
  page changes. No protocol or empty case is written for it now.
- **Files forced in past the ignore rules get a grep of their own.**
  `--untracked` passes over every tracked file a rule matches, `built/` or
  `*.log`, as `git add -f` puts in (git 2.56.1).
  `ls-files -ci --exclude-standard` lists them while the first grep runs, 0.14 s
  on 100,000 tracked files against the grep's 1.04 s, and a grep of those paths
  alone follows, merged into path order. Most worktrees have none, so no second
  grep.
- **Matches found by colour, not by searching the line again.** `--color=always`
  with only `color.grep.match` set wraps each match in `ESC[7m` and `ESC[m`, so
  a regular expression, a case fold and a whole word mark exactly what git
  matched. The user's own `grep.column` and `grep.fullName` are overridden
  through `GIT_CONFIG_*`. Cost: a line holding those bytes itself marks its
  matches wrong. git keeps a UTF-8 byte-order mark at line 1's start and a file
  tab drops it, so the parser drops it too and the columns agree.
- **`--null` ends the path and line number with a NUL**, so a name holding a
  colon or a newline parses. A record is `path NUL line NUL text LF`.
- **Regular expressions are POSIX extended, `-E`**, which every git has; `-P`
  needs a git built with PCRE. An expression git refuses shows its message under
  the field.
- **git runs in `en_US.UTF-8`, `LC_ALL` set for the search alone.** An app
  opened from Finder has no locale, and in C git folds no case past ASCII and
  splits a character at `.`. English keeps git's messages the English the app's
  alerts read.
- **Whole Word drops what git's `-w` lets through.** git reads a word's edge by
  the byte in any locale, so `caf` matched inside `café`; the parser drops a
  match touching a letter, digit, mark or `_`, and a line left with none.
- **Streamed, a file at a time.** `ProcessRunner` forwards stdout chunks as they
  come, so a large repository shows its first files before git ends. Ending the
  stream stops git through its `ProcessStopper`, as cancelling a task does not
  kill a child. git stops just past the cap without the reader too, as the
  stream holds every batch not yet read and a busy main thread reads none. Past
  it, not at it: the reader marks the list capped only on a match it cuts.
- **Text holding a newline finds nothing, and git never runs.** git splits a
  pattern at each newline and finds a line holding either part.
- **150 ms after the last key, and one search at a time per worktree.** A new
  query ends the running `git grep` first. The old rows stay until the new
  search's first batch, so the list does not blank on each key; typed back to
  the query they answer, they stay until the search ends.
- **Capped at 5,000 matches, a line at 1,000 characters around its first
  match.** A minified file git tracks could otherwise hold the list for seconds.
  A file comes from the parser 1,000 lines at a time too, so one huge file
  reaches the cap, which stops git, before git has read it all. The cap never
  splits a line, but keeps a first line past it, so a minified file sorting
  first shows rather than "No matches"; the footer says "First" past it. A line
  git lists with no match coloured, an expression matching empty text such as
  `^`, counts as one, or the cap would never come. The row cuts again to keep
  the first match within 16 characters of its start in a narrow panel.
- **Searched again when the worktree's files change while the page shows** in a
  window someone can see, the whole list swapped in once the new search ends,
  one at a time with one asked meanwhile running after. A change git ignores
  searches nothing, `npm install` writing there constantly, and so does a change
  to git's own files alone, a prompt's `git status` writing the index on every
  command. So does a change inside a submodule or a nested clone, which the
  search never reads; `.gitmodules` names the first, one small file read per
  batch, and a `.git` at a folder's top the second, each folder asked once per
  batch. A change to a listed file, or a folder holding one, runs it again
  without asking git, which may read the folder as ignored once `git rm` takes
  the file from the index. The changes let pass as ignored are kept until the
  search next runs and asked about again when git moves, as a checkout may write
  a forced-in file a batch before the index: one `check-ignore` of their top
  folders per move while any are kept. The check runs after the status reads, so
  no badge waits on it. Cost: untracking an ignored file, or `git add -f` or an
  `info/exclude` edit touching a file unchanged since the search, shows once a
  file in the worktree next changes. Any other change, during the first search
  too, while the page is away or the window covered marks the search stale, and
  it runs again once shown, front or behind; showing it with nothing changed
  runs no git.
- **The query and results are kept per worktree for the run**, as find text is
  per pane. A new query shows every file, none collapsed from the last, and no
  line selected, so Return opens its first line. Not saved: a stale list after a
  relaunch would mislead.
- **A match opens its file tab with the find bar holding the text that
  matched**, the match on that line selected, so Cmd+G walks the rest of the
  file. Find in a file tab is literal and folds case, so a regular expression's
  match is found as its text. The line on disk and the column git matched at are
  taken by the tab's next find of that text, read or not, so a whole word's
  match is selected and not the same letters inside a longer word before it. A
  tab with a read on its way takes them on that read, its text older than git's,
  unless a step has moved on first. A Markdown or SVG tab on Rendered selects
  the page's first match, its lines not being the file's.
- **Up and Down in the field walk the lines; Return opens one.** A collapsed
  file's lines are skipped. A line selected before its file was collapsed is
  stepped from where it sits, and Return still opens it. Return typed before the
  new text's search lands waits for its first file, so it never opens a line of
  the text before. `onKeyPress` on the field, not an `NSTextField` subclass as
  the quick switcher has.
- **No replace.** File tabs are read only, and edits across a project are an
  agent's job here.
- **`multishell files search TEXT`** sets the page's query on the worktree in
  view, panel or window shown or not, as only git runs, searches afresh even for
  the same query, keeping the list shown for that query until the new one is
  whole, and answers once that search ends, with each file's lines as JSON and
  the query they answer. A rerun queued behind it is not waited for, or a steady
  writer would hold the answer forever. A line cut around its match says so,
  `isCut`. A search cleared before git answers is refused, not answered with no
  matches. Options follow the text, as every command's do. There is no `--json`:
  every `files` command prints JSON.
- **Submodules are not searched**, `--recurse-submodules` refusing
  `--untracked`. The search sets `submodule.recurse=false`, or a user setting it
  true would see git's refusal for every query.

## Reviewed and left as is

- **The cap counts files in git's order.** With `--untracked` git walks the
  worktree and lists files in full-path byte order, untracked among tracked
  (checked on git 2.56.1), so the first 5,000 are the first in the list. Files
  forced in past the ignore rules come after, as their grep runs second.
- **Up and Down walk the rows on screen while a new query's search runs.** They
  are the rows the user sees; Return alone waits, as it opens a file.
- **A watcher batch matches its paths before the search's ignore check, not
  after.** The status loop already asks git per worktree on the same match, so a
  worktree added during either await costs one batch matched to its parent,
  which the next event or the sixty-second round reads again.
- **Rows are rebuilt from the results on every state write**, Up and Down
  included. 5,500 rows took 4.7 ms a step in a debug build, inside a key
  repeat's 33 ms; a cache would be one more thing to keep in step.
- **A matching line is a hit and a coloured range in it a match**, from git's
  output to the row (`TextSearchHit`, `TextSearchHitRow`, `selectedHit`), so a
  row's `matches` never reads as a match holding matches. The user-facing words
  stay "match" and "matches".
- **Deleting a folder git ignores searches once again.** git reads a gone
  `dist/` as not ignored. Skipping every path gone from disk was tried and
  missed a deleted `.gitignore`, which adds matches, and a file deleted while a
  search ran, which the shown list did not hold yet.
- **A double-click on the panel's edge puts Search back to its first width**, as
  Review's. Its rows cut their lines, up to 1,000 units each, so fitting them
  would mean measuring 5,000 rows to reach the widest the panel goes anyway.
- **A line with no match coloured opens its file at the top.** An expression
  matching empty text, `^` or `x*`, lists every line, or every blank one for
  `^$`, so it finds no line in particular. A file tab moves only through its
  find, and an empty match leaves it nothing to find.
- **A match running past the 1,000-unit cut opens on its shown part.** The find
  bar holds at most 1,000 characters and the selection starts where git's match
  does; carrying each match's whole length would put a minified line in the bar.
- **A match past column 10,000 selects nothing, or the same text earlier on its
  line.** A file tab cuts each line there, so the match is not on screen, and
  the tab moves only through its find.
- **Files sort by Swift's string order, not git's bytes.** A decomposed name,
  `e` and U+0301, sorts after `f.txt` where git sends it before. Each piece of
  it still merges into one row, as the order is kept as the list grows.
- **The tests that `files search` and a query typed back keep the list shown
  wait a second for it to change.** A kept search holds its batches until git
  ends, so there is no event to wait on; the second starts once fake git has
  printed its lines.
- **`NestedRepositoryFolders` walks a path down; `RepositoryLocation` walks it
  up.** The watcher stops at the first `.git` from the top and keeps each answer
  for the batch; a file tab wants the innermost for one file. One walk up would
  stat every folder a build writes inside a clone.
- **The field's claim runs a turn after it appears even if it has gone.** Cmd+F
  and a worktree switch are two key presses, so no switch removes the bar inside
  the turn before its claim.
- **A space or a lone `!` typed in the paths field searches again.** The
  pathspecs are the same, but the next word typed searches anyway. Comparing
  pathspecs instead would mean moving the results' query along with the field's
  wherever the two are compared.
- **A Cmd+Shift+S request stays if its page shuts before the field appears.**
  Two key presses are two events, and SwiftUI draws the field between them, so
  the field takes the request first.
- **The toggles' `Aa`, `wd` and `.*` are not in the catalogue.** They are
  glyphs, the same in every language, drawn verbatim from a `String`; their help
  text is translated.
- **One name tracked in both NFC and NFD makes one row.** Swift's string `==`
  folds the two, so their lines merge; on APFS they are one file anyway. Keying
  results and row IDs by bytes would be for a repository committed elsewhere
  with both names.
- **A change outside the paths field's paths still searches again.** The rerun
  reads only those paths, so it costs what the search does; dropping changes
  here would mean a second reading of git's pathspec rules, globs and magic.
- **A folder `.gitmodules` names counts as a submodule, gitlink or not.** The
  index takes a git run per batch to read; a stale entry left after
  `git rm --cached` hides that folder's changes until another one searches
  again.
- **The unasked focus tests wait 30 main-actor turns, not for an event.** The
  claim is queued as the field appears, so it runs within the first turns
  whatever the load; nothing marks a claim that declined.
- **A match overlapping an earlier copy of its text selects that copy.** A file
  tab's find walks matches that do not overlap, as an editor's does, so `==` in
  `x ===` is found at the first `=`; finding git's would change what Cmd+G steps
  through.
