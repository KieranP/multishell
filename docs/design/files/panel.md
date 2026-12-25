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
  status, so an install or a build writing constantly lists nothing again. An
  ignored folder is read from disk each time it opens, the rows it last had
  shown meanwhile, and once more with each listing while open.
- **An open ignored folder follows its files** while the Files page is on
  screen: it alone is read again, one level, once a burst has settled and the
  last read has rested ten times its cost, as a file tab's does. A write under a
  shut one reads nothing, a folder left open in it being read as it opens. Nor
  does one under a shut plain folder: it stays owed until that folder opens or a
  filter, which looks past plain folders, is typed. Cost: an ignored file or
  folder new outside them waits for the next listing. One opened through a link,
  as pnpm makes its packages, follows the folder the link leads to.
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
  screen at their ideal widths, since a lazy list holds only those on screen:
  every sidebar row, and the panel's 64 longest by characters, as it can list
  thousands. A row's parts are added from its measured texts and its own sizes,
  so no layout runs. A services' page wraps rather than truncates, so there it
  goes back to the first width.
- **Each side takes at most half the room it shares with the tabs**, never less
  than its minimum. A fixed 560 pt cap cut a deep path's fit; with none, a fit
  to a 1000 pt path and then a narrower window left the tabs 50 pt. Both widths
  are solved together so the layout and `multishell window` agree.
- **A click on a row's git badge opens the panel on Changes under Modified**,
  its filter cleared, what the badge counts. In the worktree in view it opens no
  first tab, and where the folder is gone nothing follows the alert. A screen
  reader finds the same under every worktree, badge or none
  (appearance/screen-reader.md).
- **Copy Path copies the absolute path**, as the worktree's own does. A row's
  menu also offers Open in Editor and Reveal in Finder, Show in File Manager on
  Linux, both only for a file on this machine, as no app here can open a remote
  host's path.
- **The file whose tab is in front is lit**, or the one at the top of the All
  changes tab in front, its change letter's square then taking the panel's own
  background, as its shade is lost against the selection's. Up and Down do not
  walk the Files rows; they walk the Search page's lines.
- **A name too long for its row is cut in the middle**, keeping its extension; a
  filtered file's folder is cut at its start, keeping the folder nearest it.
- **No drag out of the panel**, an app drag staying in its window
  (tabs-and-groups/groups-and-dragging.md); a file URL would let Finder move the
  file.
- **The panel's worktree is listed on its host's daemon whenever a change would
  move what it draws** while the panel lists Files or Changes, the paths, the
  changes and their counts in one reply, so the tree and the footer never
  disagree. The status read's own pace paces it. A change while a list is read
  lets it land and lists again after ten times what it cost, so files that keep
  changing neither hold a slow list back nor have two read at once; a switch of
  worktree, scope or base drops the one under way and reads at once. A list that
  failed waits the same ten times, one the connection cut off setting no wait. A
  search the connection cut off runs again once the host is back. The list shown
  stays until the next lands, unless it counts from elsewhere: a switch of scope
  draws none.
- **Each status read carries two marks, one for Modified and one for Branch, and
  the list is read again when its own moves.** The first hashes `HEAD`'s commit,
  each changed path with its lines and every new file's name, so a renamed new
  file or a dropped commit moves it though every count stands. The second hashes
  the base's commit and each changed file's size and date, for Branch, where an
  edit may move no count. A scan that finds the base moved folds its commit into
  the last marks read, and tells them again without a read.
- **The two marks cost one `lstat` a changed file**, the rest being in what the
  status read already has. A tree nobody wrote to, and a fetch that moves only
  the arrows, read no list, which is 0.42 s of git on 96,000 files, 0.15 of it
  for what git ignores. Cost: a `git sparse-checkout set` on a clean tree moves
  neither mark.
- **The rows are built on the main thread from the last listing**, again only
  when the listing, an opened folder, the filter or the page changes, and the
  list draws only the rows on screen. Not measured at the 200,000-path cap.
- **Only the panel's own worktree keeps its listing, and only while Files or
  Changes shows**, that of the Linux kernel and its tree holding about 80 MB;
  coming back reads it again, from its top. What was opened, filtered and
  searched stays for the run. Cost: with another page up or the panel shut, the
  quick switcher asks git for its files.
- **A submodule's folder opens as a repository of its own**, and so does a
  nested clone, since the worktree's git lists the folder and nothing in it. Its
  rows are marked with its own changes against its own `HEAD`, on Files alone:
  they stay out of the worktree's Changes list, its footer and its folders'
  dots, which are what the worktree would commit. One nobody has initialised
  lists empty: `git -C` there runs against the parent, so the folder must be
  git's top for it, as a linked worktree inside this one is. An opened one is
  read again with the worktree's list, so an edit inside a nested clone, which
  moves no status of the worktree's, shows at the next list. Where git no longer
  finds a repository in the folder, the worktree's own would answer for it, so
  that read counts as failed and the files last read stay.
- **A file a sparse checkout leaves off disk lists greyed and does not open.** A
  click on it beeps in Files, and in Changes goes to it in All changes.
- **The pages are glyphs on the panel's header, which reaches the window's
  top**, as Orca draws them, so the worktree's header ends at the panel's edge
  and at the narrowest loses its names before its actions menu.
- **A file taken out of the index but left on disk counts both its entries** in
  the list, as the badge does, while its tab draws it as the new file it is: the
  row says `+2 −2` where the tab says `+2`.
- **Review's glyph carries a dot while a comment waits, not a count**, as the
  switch carries none (files/review-comments.md). services/reads.md has when the
  PR and CI pages read.
- **Show Hidden Files is one global switch, on by default**, because the panel
  listed ignored files before the switch existed. Hidden means what git ignores,
  and the quick switcher finds none of it either. What was read stays in memory
  while hidden, so turning it on finds the open folders again.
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
  neither, and parts a foot with `·` as the sidebar's does. Resting on a page's
  foot shows all of it, since a narrow panel cuts it.
- **Every column's foot is one line at one height**, the sidebar's and each
  page's, Review's and the services' Send foot included: a name that wrapped to
  two lines moved the panel's bottom edge between pages. Only a Send's note
  stacks over the foot, said until the next Send.
- **No page carries a title of its own**, the glyph tabs naming it (owner's
  choice, 2026-11-29).
- **The View menu's Files, Search, Changes and Review Pane items take
  Cmd+Shift+F, S, C and R on macOS and Ctrl+Alt with the same letters on
  Linux**, where Ctrl+Shift+letter belongs to the terminal. Each item shuts the
  panel where its page is the one showing. Close Find is Cmd+Option+F, as Files
  Pane has Cmd+Shift+F. While the panel is shut, the worktree's header carries
  its toggle, bar under a stage, where the panel cannot show.
- **The panel's width is saved as `filesPanelWidth`**, beside the sidebar's, 250
  pt at least, 280 at first, and at most half the room left of the sidebar.
- **Changes carries a ± button beside its filter**, a square the field's height
  and fill, that opens the worktree's All changes tab or turns to it. Files and
  Search lack it, the tab showing changes alone.

## Reviewed and left as is

Raised by reviews and settled; a review need not raise these again.

- **`files expand`, `collapse` and `filter` build the rows twice**, once to find
  the folder or under the old filter, once to answer. The two are of different
  panel states, the second the one the reply lists, and each is the one the
  panel would build on its next draw.
- **The panel's page named "mode" in code** (2026-11-04 review): the type is
  `FilesPanelMode`, the UI and these docs say page. Renaming the type would
  touch the persisted `filesPanelMode` key and the command line's setting name.
