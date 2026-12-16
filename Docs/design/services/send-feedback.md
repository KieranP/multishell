# Sending feedback to an agent

The PR and CI pages send a pull request's failing checks, its unresolved review
threads and a CI run's failed jobs to an agent pane (issue #34). Mockups on the
issue.

- **The pages send, not Review.** An "Add to Review" on each item, so one Send
  carried everything, was offered and not taken (owner's choice, 2026-11-19).
- **The foot and picker are shared, under the one word "handoff"** (owner's
  choice, 2026-11-19). One pick per worktree serves all three pages; why a Send
  sent nothing is kept per page. The foot is a view of its own, so an agent's
  state change, or a log read's count, redraws the foot and not the page.
- **A page's rows are a view GPUI keeps drawn**, told to draw again when what
  they list changes: the window draws from its root on any change, so a foot of
  its own was not enough. With a screen reader on they are drawn each time, as
  GPUI leaves a kept view out of what the reader is given.
- **"Send to" goes in a panel too narrow for it, the picker and Send whole.**
- **Send's tooltip says what it would carry**, its label having no count
  (files/review-comments.md).
- **The open picker lists upward**, the foot being at the window's foot.
- **An agent on another host gets its file there.** The host's daemon writes it
  to the drops directory beside its own state and answers with the path the
  mention names, this machine's file being out of the agent's reach. It sweeps
  as it writes, since it may run for weeks without a launch. A host that is away
  is sent nothing. Cost: where the paste then fails, the file waits for the
  sweep, as no request deletes one.
- **An item is marked sent only once the pane's connection takes the paste.**
  That is as far as the app can see: whether the agent reads the file is the
  user's Return.
- **The pane's agent is looked at again before the paste**, a file on another
  host taking a round trip: a shell left in its place would be typed the
  sentence.
- **A failing required check and every thread start checked, an optional failing
  check unchecked.** A passing row keeps the empty checkbox slot, so the
  Required tags stay in one column.
- **A step has a checkbox of its own, mixed where only some under it are
  checked.** "Check all" and "Uncheck all" were mocked and replaced (owner's
  choice, 2026-11-19). It answers bot reviewers that leave thirty threads. It
  speaks of the unsent items alone, and goes once all are sent.
- **A checkbox is the system's blue, not the theme's accent**, and grey where
  the window has no keyboard, as AppKit drew the Swift app's. On Multishell Dark
  the accent is a grey that reads as disabled.
- **A row's checkbox sits beside the row's button, not in it**, so a click on it
  opens no page and a screen reader meets both.
- **A collapsed step says "1 to send"**, since Send carries its checked items
  unseen.
- **Threads list under the review step, or a Comments step of their own**, since
  an unresolved thread neither passes nor fails. A merged or closed pull request
  lists none.
- **A sent item's checkbox becomes a green bubble**, a paper plane. Review's
  "Sent to Claude Code" chip was mocked and dropped: it took a line per item. A
  click on the bubble checks it again, to send the item again.
- **Item keys change where the thing does**, so a rerun or push needs no code to
  clear a bubble: a check by its pull request, name, link and head, since two
  checks can share a link and some keep theirs across a push, and a pull request
  opened again from the same head is a new one to answer (the Swift app carried
  the mark over); a thread by its id and newest
  comment, so a new comment comes back checked; a CI job by run, its place and
  job id, two workflows able to share a name, and whether its report was read,
  so one sent while its run went comes back checked when the report lands; Run
  output by run and its text's hash, a CircleCI rerun keeping the run's id.
- **Choices and sent marks are runtime state**, not saved as Review's comments
  are: a relaunch shows everything unsent, which costs a second send at most. A
  kind's keys are let go only once that kind's read answered, so a failing
  thread read still lets the checks' old keys go. A failed run's jobs keep
  theirs while its report is unread, or one sent with its report would come back
  unsent.
- **A worktree on another commit than the failure ran on is told so** in the
  item's caveat, without saying which is ahead: Update branch on GitHub puts the
  head past the worktree, unpushed commits the other way. Commits match by
  prefix, as 1.11 of `circleci` prints seven characters.
- **Logs and reports keep their last 80 lines**, a count of those cut said
  first. Where a build fails is at the end, and a whole log is not for an
  agent's context. The number is a choice, not a measurement.
- **An Actions check's log is read at Send from the job's REST endpoint**,
  `gh api --hostname <host> --allow-escape-sequences repos/<owner>/<repo>/actions/jobs/<id>/logs`,
  the job id from the check's link (`/actions/runs/<run>/job/<job>`, seen on
  #43). `gh run view --job` refuses every job until its whole run ends, so a
  lint job failing early sent no log (seen on #46). The endpoint gives the whole
  job, the runner's cleanup after the failure, so the log ends at its last
  `##[error]` line. Each line carries a timestamp, a step's first line a
  byte-order mark before it. Only the last 160 lines are cleaned, those before
  them counted so the cut is said in the whole log's terms. A line ends at `\n`
  alone, so a progress bar's frames stay in its line, spaces between them. A
  check from any other CI sends its name and link.
- **A log is read as it comes and never held whole**, its end at most 256 KB: a
  log can be hundreds of megabytes, and one line a whole minified file. A line
  kept in part counts among those cut.
- **Only a job on the pull request's own host is asked about**: a check's link
  is whatever its poster wrote, and `gh` sends the host named the login's token.
- **Escapes and control characters are taken out of the whole note**, as anyone
  who may comment writes some of it. A bare `\r` in a log becomes a space, since
  Markdown ends a line there and the rest would leave the quote.
- **While logs read, Send is off**, so a second click sends nothing twice: a
  Send with checks is claimed before any read. `pr send --threads` goes
  meanwhile, as no log holds it up. A claim is one page's: the CI page can send
  while the pull request page reads its logs, the two sharing no item.
- **An item is held from the last look at the boxes to its mark**, its note being
  written off the main thread. The Send reading logs leaves out a thread that
  went or is on its way, and one with only held items is refused as under way.
  Cost: where the holder's paste then fails, the thread waits checked for the
  next Send.
- **Ctrl-C on `pr send` or `ci send` stops it until the paste itself**: the
  page's Send is offered again at once and nothing is marked. `gh` runs on to
  its end, and a note half way to its file waits for the sweep.
- **A Send off the PR page, or with the app in the background, reads its checks,
  their head and its threads first**, as the page reads them only while shown
  and frontmost, so none sent are stale. A box nobody has seen is not sent
  checked. Send goes to the pane the picker showed, or nowhere: one closed
  meanwhile gets nothing, the foot says so, and the items stay checked.
- **A log that fails to read is sent anyway**, `gh`'s words as its caveat: the
  agent can open the link, and one log should not hold back the rest.
- **The CI page reads nothing new.** It sends the report its page already read.
  Only the newest run's jobs can be sent; earlier runs are history. A job that
  failed while its run still goes has no report until the run ends. It offers
  nothing until the run's workflows are read, as the whole report would be one
  Run output, sent again as jobs once they land.
- **A report too long to keep whole is said to be**, of Run output and of a job
  it has nothing on: the daemon keeps 40 parts, so "says nothing of this job"
  could be false (the Swift app kept them all).
- **Report text naming no listed job is "Run output"** with a checkbox of its
  own: it can be the only failure, a config error before any job ran. A job that
  passed cannot be sent, a rerun's passing job sharing a failed one's names.
- **Unresolved threads are read through `gh api graphql`** (`reviewThreads`, a
  hundred a page, ten pages at most): `gh pr view` does not say whether a thread
  is resolved. Thread text is kept for the panel's worktree alone, as run
  details are. Only the first comment's hunk is asked for: it places the thread.
- **An outdated thread is labelled by the line it was written on**, its `line`
  being gone.
- **A thread's row shows GitHub's `bodyText`, the agent gets `body`.** Bots such
  as Greptile open with an HTML badge, so the raw body showed
  `<a href="#"><img …` in place of the comment. The agent keeps the markdown,
  code fences and all. A stand-in's comment shows its `body`, having no
  renderer.
- **A thread's login truncates before the row widens.** Held at its full width,
  `github-code-quality` beside Outdated drew past the panel's narrowest and over
  its resize handle, which then took no drag.

## Reviewed and left as is

- **A CircleCI job and its pull request check are two items.** Counting them as
  one needs the check's link matched to the job's id, which nothing here has
  shown can be done.
- **A thread's comments are its first hundred.** No review thread seen comes
  near; paging them would be a query per thread.
- **The PR page's Send keeps the pull request it began with.** A push during the
  log reads leaves the checked checks in, the checks list being the one it drew.
  Only a checks read at the new head between them would drop them, and those
  would be the old head's.
- **Send's focus after the log reads does not move the selection.** Taking the
  agent's tab focuses it within its worktree; selecting another worktree during
  the reads keeps it selected (tried on 2026-11-19).
- **Review keeps its own receipt.** It clears when a comment is added, a rule
  about comments; the PR and CI pages' clears when none of their items is marked
  sent. One store would hold two rules.
- **A worktree removed during the log reads leaves no note behind.** A miss is
  kept only for a listed worktree. Until 2026-11-28 the Send stored "gone by the
  time the logs were read", which a worktree made again at that path showed.
- **A Send whose file cannot be written answers `pr send` with the error's
  alert**, not with a refusal of its own: a request's alert is its answer
  (agents/command-line.md), and the app presents the write's error.
- **`review send` with a file it cannot write answers with the write's alert**,
  not "pane has no shell yet", and no window shows that alert.
- **A Send clicked as the picked agent exits, its pane still open, says its
  pane took no paste.** The shell left there was sent nothing, which is all that
  is known.
- **A script's `--to` naming a closed pane notes "The pane picked has closed"
  over the page's foot**, as a script's other misses are noted there. Telling it
  from the page's Send would need a flag.
- **A thread's comment text goes to the agent as written**, a bot's own headings
  included: escaping it would change the code it quotes, as
  files/review-comments.md settles for Review's comments.
- **The PR page reads its threads twice a draw**, once for the merge path's
  count and once for its rows and foot. Both run in one synchronous draw on the
  main actor, so no read lands between them; one is a dictionary lookup.
- **Unproven: a failed log taking past the 30 s read timeout.** It would be sent
  with "did not answer in time" as its caveat. No log here has come close.
- **Unproven: a thread on removed lines, or on several, is labelled by one line
  number.** GitHub's `line` may be the base file's for a removed line, and a
  range shows its last line; the quoted hunk still places it. Asking for
  `diffSide` and `startLine` would say more.
- **`pr send` off the page sends checks with no word of a threads read that
  failed** (bug hunt, 2026-11-20): one kind's failure should not hold back the
  other, as on the page
  (`aPageWhoseThreadsCouldNotBeReadStillSendsItsCheckedCheck`).
