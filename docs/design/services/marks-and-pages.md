# Marks and panel pages

A worktree's pull request and its newest CI run, drawn on its row and on the
Files panel's pages.

## On the row

- **The pull request glyph is green only where the host would merge it now**
  (GitHub's `CLEAN` or `HAS_HOOKS`), so an approval still waiting on checks is
  not. Changes requested is red whatever GitHub says. A conflict's dot wins over
  auto-merge's, as the conflict is what needs the user.
- **A pull request waiting on a person is on hold, not running**, as a CI run on
  hold is, since either may wait days. The ring turns only while a machine
  works, and stays still under Reduce Motion.
- **The merge glyph takes the theme's `ui.git.merged`**, the colour of the badge
  it replaces; the rest take `ui.pull_requests` and `ui.ci`, and a grey, as a
  cancelled run's, that of the area it is drawn in.
- **Every services glyph is drawn for the app**, and so is the Files tab's file
  tree: two overlapping pages already mean Copy, on the app's own button.
- **The glyphs sit just after the git changes, left of the terminal count.** A
  click on one opens the panel on its page. The window's header shows neither,
  as the row and the panel already do.
- **A crowded row drops its terminal count, then these glyphs, then its git
  state**, which says what removing the worktree would lose.
- **A shown pull request replaces the merged badge**, a closed one too, as its
  own glyph says how it ended.

## The pages

- **A link opens on this desktop, whichever host the project is on.** A pull
  request's address is the one `gh` read it with, and a CI run's is asked of
  `circleci run open`, so an Enterprise host or CircleCI server opens its own.
  Only an http or https address is opened.
- **A page whose tool has gone shows Files**, rather than a page nothing can
  fill.
- **A services page drops the Files listing**: it lists no files, and that of a
  repository the size of the Linux kernel's takes about 80 MB.
- **A page reads only while it shows and the app is in front**, and only what is
  due. A turn of the page or a change of row asks for nothing already read, and
  rows passed quickly read nothing: arrowing through ten would otherwise ask
  `gh` twenty times. See [reads.md](reads.md).
- **Run details are kept only for the panel's own worktree**, so other
  worktrees' workflows and reports do not sit in memory. A return to a row asks
  again only when due.
- **An answer that changed nothing redraws nothing.**

### The CI page

- **A run's details are read again at most once a minute while it runs.** A
  settled run's are read once, and once more as it ends, as a run can read as
  failed while jobs are still going.
- **The CI card shows the newest of the branch's list, unless the row found
  another run since that list was read**: the two are read apart, so either can
  be behind. A list that failed to read says nothing of the row's run, which
  stays.
- **An earlier run's workflows are read as it is opened**, never with the list:
  ten runs would be ten calls for a page opened to see one.
- **A failed run's report is cut to a size the page can draw whole**: the first
  1 MB `circleci` prints, 40 parts of it, and of each its last 200 lines or 16
  KB, where the failure is. The page says what it leaves out. Cost: past 1 MB or
  40 parts, a later job shows no text. The numbers are choices, and Send's 80
  lines fit within them.
- **Terminal escapes and control characters are taken out of a report**: copied
  text can be pasted at a prompt, where an escape could end the paste early.
- **The CI card's link opens the branch by its upstream name**, as that page
  shows a run the row may not have.

### The pull request page

- **Checks are two calls run together**, `gh pr checks` and
  `gh pr checks --required`, the second being the only way `gh` says which are
  required. It exits 1 for a failing check and 8 for a pending one with the list
  printed either way, and 1 with no list where there are no checks, which is
  read as an empty list.
- **A rerun is listed once, as its newest job**, the one with the higher number
  in its link: `gh` lists it beside the run it replaced.
- **Whether a pull request can merge is the panel's own verdict**, drawn as the
  merge path's steps; see [merge-path.md](merge-path.md). GitHub answers
  `mergeable: UNKNOWN` until it has worked conflicts out, which the panel says
  as checking rather than as none.
- **Checks count only for the head they were read at**, so a push leaves the
  verdict waiting on the new head's.
- **The host's own "blocked" is said only where nothing else accounts for it**,
  such as a rule for signed commits.
- **Both pages send what failed to an agent**; see
  [send-feedback.md](send-feedback.md).

## Reviewed and left as is

- **Two switches word blockers**, `MergePath`'s steps for the panel and
  `PullRequestBlocker` for the row. Their shared cases already name the same
  catalogue keys; one type would tie the panel's verdict to the host's answer.
- **A failed `gh pr checks --required` fails the checks read.** Keeping the list
  with nothing required would call every required check optional and could call
  a blocked pull request ready; the next read asks again.
- **The glyph's green and the page's Merge can briefly disagree.** The glyph
  takes GitHub's own `mergeStateStatus`; the merge path weighs the checks,
  reviews and blockers it lists. GitHub answers `UNKNOWN` for a while after a
  push, and the glyph waits for its answer.
- **A pull request GitHub calls `CLEAN` with a review still required is green**
  and says both: GitHub lets that viewer merge past the review.
- **A rerun that starts and fails between two reads keeps the first attempt's
  report.** Unproven: it holds only if `circleci` keeps a run's id across a
  rerun, which no output here has shown.
- **Each row glyph keeps its own spoken label** though the row is read as one:
  they are read while the row is being renamed, when they can be reached.
