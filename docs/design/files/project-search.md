# Project search

The Files panel's Search page, issue #52. Why each part went the way it did.

- **A page in the Files panel, between Files and Changes (owner's pick), not a
  sheet or the quick switcher.** A match opens its file tab and the list stays
  beside it, as Changes does for a diff. Cmd+Shift+S, beside Files, Changes and
  Review, and a toggle like them; opening it asks for the field. The glyph, the
  View menu and the Shortcuts list put it in that order.
- **`git grep`, not ripgrep.** On this repository, warm, 0.14 s against 0.23 s
  for about 11,550 matches, with no 5 MB binary to bundle and sign. It searches
  the files the panel lists, the index plus `--untracked`, through every ignore
  source git reads, where ripgrep's own `.gitignore` reading could differ.
- **Files git ignores are left out.** Searching them would take a second reader,
  one that walks the ignored folders the panel already lists from disk and adds
  to the same results. The page would not change, and nothing is written for it
  now.
- **Files forced in past the ignore rules get a grep of their own.**
  `--untracked` passes over every tracked file a rule matches, `built/` or
  `*.log`, as `git add -f` puts in (git 2.56.1).
  `ls-files -ci --exclude-standard` lists them, 0.14 s on 100,000 tracked files
  against the grep's 1.04 s, and a grep of those paths alone follows, merged
  into path order. Most worktrees have none, so no second grep. The daemon lists
  them beside the first grep, which took a search of 2,400 files from 82 to 57
  ms.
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
- **git runs in `en_US.UTF-8` on macOS and `C.UTF-8` on Linux, `LC_ALL` set for
  the search alone**, glibc having no `en_US.UTF-8` until it is generated. An
  app opened from Finder has no locale, and in C git folds no case past ASCII
  and splits a character at `.`. English keeps git's messages the English the
  app's alerts read.
- **Whole Word drops what git's `-w` lets through.** git reads a word's edge by
  the byte in any locale, so `caf` matched inside `café`; the parser drops a
  match touching a letter, digit, mark or `_`, and a line left with none.
- **Read as git prints, and shown as it is read.** The daemon parses each piece
  of git's output as it comes and sends its files on under the request's id; the
  reply after them says only whether the list was cut, or why git failed. It
  stops git just past the cap, past it and not at it: the list is marked capped
  only on a match it cuts. A new query sends a stop for the running one, which
  ends its git, and files still on their way from it are dropped.
- **Text holding a newline finds nothing, and git never runs.** git splits a
  pattern at each newline and finds a line holding either part.
- **150 ms after the last key, and one search at a time per worktree.** A new
  query ends the running `git grep` first. The old rows stay until the new
  search finds its first files, or ends with none, so the list does not blank on
  each key.
- **A search of the query already listed swaps its rows in once it ends**, one
  typed back to and a rerun alike, or the list would shrink to the first files
  and grow again under the reader. Where git fails partway, what it had found
  stays listed under the reason.
- **Capped at 5,000 matches, a line at 1,000 characters around its first
  match.** A minified file git tracks could otherwise hold the list for seconds.
  A file comes from the parser 1,000 lines at a time too, so one huge file
  reaches the cap, which stops git, before git has read it all. The cap never
  splits a line, so a minified first line holding more matches than the cap
  shows whole, rather than "No matches". Past the cap the footer says "First".
- **A line git lists with no match coloured counts as one**, or an expression
  matching empty text, such as `^`, would never reach the cap.
- **A row cuts its line again in a narrow panel**, to keep the first match
  within 16 characters of its start.
- **The page searches again when the worktree's git status moves while it
  shows**, or on showing it where one moved since, the list swapped in once the
  new search ends. An edit that leaves a file's line counts as they were moves
  it too. A change git ignores moves no status, nor does a change to git's own
  files.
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
  new text's first files land waits for them, so it never opens a line of the
  text before, and typing on keeps it waiting for the last text. A selected line
  a rerun no longer lists gives way to the first. A key context around the field
  binds Up and Down, which a one-line field leaves free.
- **A line's row is 2 pt shorter than its file's**, and the footer spins while
  git runs, a rerun of the rows shown included. The list lays out only the rows
  near the screen, so a step from the field to a row far off scrolls by the
  heights it has measured.
- **Why a search failed can be selected and copied**, git's words on a pattern
  being what one looks up. It is a text field that takes no edit and no Tab.
- **No replace.** File tabs are read only, and edits across a project are an
  agent's job here.
- **`multishell files search TEXT` sets the page's query on the worktree in
  view**, panel or window shown or not, as only git runs. It searches afresh
  even for the same query, whose list stays until the new one is whole. It
  answers once that search ends, with each file's lines as JSON and the query
  they answer. A rerun queued behind it is not waited for, or a steady writer
  would hold the answer forever. A line cut around its match says so, `isCut`. A
  search cleared before git answers is refused, not answered with no matches.
  Options follow the text, as every command's do. There is no `--json`: every
  `files` command prints JSON.
- **Submodules are not searched**, `--recurse-submodules` refusing
  `--untracked`. The search sets `submodule.recurse=false`, or a user setting it
  true would see git's refusal for every query.

## Reviewed and left as is

- **The cap counts files in git's order.** With `--untracked` git walks the
  worktree and lists files in full-path byte order, untracked among tracked
  (checked on git 2.56.1), so the first 5,000 are the first in the list. Files
  forced in past the ignore rules come after, as their grep runs second.
- **Up and Down walk the last query's rows until the new one's first files
  land.** They are the rows the user sees; Return alone waits, as it opens a
  file.
- **A matching line is a hit and a coloured range in it a match**, from git's
  output to the row, so a row's `matches` never reads as a match holding
  matches. The user-facing words stay "match" and "matches".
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
- **Files keep git's byte order.** A second piece of one path, from the grep of
  forced-in files, joins its row.
- **A space or a lone `!` typed in the paths field searches again.** The
  pathspecs are the same, but the next word typed searches anyway. Comparing
  pathspecs instead would mean moving the results' query along with the field's
  wherever the two are compared.
- **The toggles' `Aa`, `wd` and `.*` are not in the catalogue.** They are
  glyphs, the same in every language; their tooltips are translated.
- **One name tracked in both NFC and NFD makes two rows**, results being keyed
  by bytes. On APFS they are one file anyway.
- **A change outside the paths field's paths still searches again.** The rerun
  reads only those paths, so it costs what the search does; dropping changes
  here would mean a second reading of git's pathspec rules, globs and magic.
- **A match overlapping an earlier copy of its text selects that copy.** A file
  tab's find walks matches that do not overlap, as an editor's does, so `==` in
  `x ===` is found at the first `=`; finding git's would change what Cmd+G steps
  through.
