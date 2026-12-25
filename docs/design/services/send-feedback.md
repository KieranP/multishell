# Sending feedback to an agent

The pull request and CI pages send a pull request's failing checks, its
unresolved review threads and a CI run's failed jobs to an agent's pane. An
"item" is one of those.

## What a Send does

- **It writes one file and pastes a mention of it at the agent's prompt**,
  Return left to the user, as Review does (files/review-comments.md).
- **Each page sends its own items**, rather than adding them to Review for one
  Send to carry.
- **The foot and its agent picker are the ones Review has**, under the one word
  "handoff". One pick per worktree serves all three pages; why a Send sent
  nothing is kept per page.
- **An agent on another host gets its file there.** The host's daemon writes it
  to its own drops directory and answers with the path the mention names. It
  sweeps old ones as it writes, since it may run for weeks without a launch. A
  host that is away is sent nothing. Cost: where the paste then fails, the file
  waits for the sweep.
- **An item is marked sent only once the pane's connection takes the paste.**
  That is as far as the app can see: whether the agent reads the file is the
  user's Return.
- **The pane's agent is looked at again before the paste**, as a file on another
  host takes a round trip, and a shell left in its place would be typed the
  sentence.
- **Send goes to the pane the picker showed, or nowhere.** One closed meanwhile
  gets nothing, the foot says so, and the items stay checked.
- **While logs are read, Send is off**, so a second click sends nothing twice.
  `pr send --threads` still goes, as no log holds it up, and so does the other
  page's Send, as the two pages share no item.
- **An item being sent cannot be sent again until that Send ends.** Cost: where
  the paste then fails, a thread another Send left out waits, still checked, for
  the next.
- **Ctrl-C on `pr send` or `ci send` stops it until the paste itself**: the
  page's Send is offered again at once and nothing is marked. `gh` runs on to
  its end, and a file half written waits for the sweep.
- **A Send off the pull request page, or with the app in the background, reads
  its checks, their head and its threads first**, as the page reads them only
  while shown and in front. An item nobody has seen is not sent. The checks are
  read again where a push moved the head meanwhile, three times at most, so none
  is sent as another commit's.

## On the page

- **A failing required check and every thread start checked, an optional failing
  check unchecked.** A passing row keeps the empty checkbox slot, so the
  Required tags stay in one column.
- **A step has a checkbox of its own, mixed where only some under it are
  checked**, for bot reviewers that leave thirty threads. It speaks of the
  unsent items alone, and goes once all are sent.
- **A checkbox is the system's blue, not the theme's accent**, and grey where
  the window has no keyboard, as macOS draws its own. On Multishell Dark the
  accent is a grey that reads as disabled.
- **A row's checkbox sits beside the row's button, not in it**, so a click on it
  opens no page and a screen reader meets both.
- **A collapsed step says "1 to send"**, since Send carries its checked items
  unseen.
- **Threads list under the review step, or a Comments step of their own**, since
  an unresolved thread neither passes nor fails. A merged or closed pull request
  lists none.
- **A sent item's checkbox becomes a green bubble**, a paper plane, as words
  would take a line per item. A click on it checks the item again.
- **An item that changes comes back unsent.** What counts as the same item:
  - A check is known by its pull request, name, link and head, as two checks can
    share a link and some keep theirs across a push.
  - A thread is known by its id and newest comment, so a new comment brings it
    back checked.
  - A CI job is known by its run, place and job id, as two workflows can share a
    name, and by whether its report was read. One sent while its run went comes
    back checked when the report lands.
  - Run output is known by its run and its text, as a CircleCI rerun keeps the
    run's id.
- **Choices and sent marks are not saved**, as Review's comments are: a relaunch
  shows everything unsent, which costs a second send at most.
- **A read that fails does not forget a sent mark**, or an item sent would come
  back unsent.
- **"Send to" goes in a panel too narrow for it**, so the picker and Send stay
  whole. Send's tooltip says what it would carry, as its label has no count. The
  open picker lists upward, as the foot is at the window's foot.
- **A page's rows are kept drawn while only the foot changes**, as an agent's
  state or a log read's count does. With a screen reader on they are drawn each
  time, as GPUI leaves a kept view out of what the reader is given.

## Checks and their logs

- **Logs and reports keep their last 80 lines**, and the count of those cut is
  said first. Where a build fails is at the end, and a whole log is not for an
  agent's context. The number is a choice, not a measurement.
- **An Actions check's log is read at Send from the job's REST endpoint**,
  `gh api --hostname <host> --allow-escape-sequences repos/<owner>/<repo>/actions/jobs/<id>/logs`,
  with the job id from the check's link. `gh run view --job` refuses every job
  until its whole run ends, so a lint job failing early would send no log.
- **That log ends at its last `##[error]` line**, as the endpoint gives the
  runner's cleanup after the failure too.
- **A log is read as it comes and never held whole**, its end at most 256 KB: a
  log can be hundreds of megabytes, and one line a whole minified file. A line
  kept in part counts among those cut.
- **A check from any other CI sends its name and link.**
- **Only a job on the pull request's own host is asked about**: a check's link
  is whatever its poster wrote, and `gh` sends the host named the login's token.
- **A log that fails to read is sent anyway**, with `gh`'s words as its caveat:
  the agent can open the link, and one log should not hold back the rest.
- **Escapes and control characters are taken out of the whole file**, as anyone
  who may comment writes some of it. A bare `\r` in a log becomes a space, since
  Markdown ends a line there and the rest would leave the quote.
- **A worktree on another commit than the failure ran on is told so** in the
  item's caveat, without saying which is ahead: Update branch on GitHub puts the
  head past the worktree, unpushed commits the other way.

## The CI page's jobs

- **The CI page reads nothing new.** It sends the report its page already read.
- **Only the newest run's failed jobs can be sent**; earlier runs are history. A
  job that passed cannot be, as a rerun's passing job shares a failed one's
  names.
- **A job that failed while its run still goes has no report until the run
  ends**, and sent before then says so.
- **Nothing is offered until the run's workflows are read**, as the whole report
  would be one Run output, and be sent again as jobs once they land.
- **A report too long to keep whole is said to be**, of Run output and of a job
  it has nothing on: 40 parts are kept, so "says nothing of this job" could be
  false.
- **Report text naming no listed job is "Run output"** with a checkbox of its
  own. It can be the only failure, such as a config error before any job ran.

## Review threads

- **Unresolved threads are read through `gh api graphql`** (`reviewThreads`, a
  hundred a page, ten pages at most), as `gh pr view` does not say whether a
  thread is resolved. Thread text is kept for the panel's worktree alone, as run
  details are.
- **Only the first comment's diff hunk is asked for**, as it places the thread.
- **An outdated thread is labelled by the line it was written on**, its `line`
  being gone.
- **A thread's row shows GitHub's `bodyText`, the agent gets `body`.** Bots such
  as Greptile open with HTML, which the raw body would show as tags. The agent
  keeps the markdown, code fences and all. A stand-in's comment shows its
  `body`, having no `bodyText`.
- **A thread's login is cut before the row widens**, or a long one beside
  Outdated would draw over the panel's resize handle, which then takes no drag.

## Reviewed and left as is

- **A CircleCI job and its pull request check are two items.** Counting them as
  one needs the check's link matched to the job's id, which nothing here has
  shown can be done.
- **A thread's comments are its first hundred.** No review thread seen comes
  near; paging them would be a query per thread.
- **The pull request page's Send keeps the pull request it began with.** A push
  during the log reads leaves the checked checks in, the checks list being the
  one it drew. Only a checks read at the new head between them would drop them,
  and those would be the old head's.
- **Send's focus after the log reads does not move the selection.** Taking the
  agent's tab focuses it within its worktree; selecting another worktree during
  the reads keeps it selected.
- **Review keeps its own receipt.** It clears when a comment is added, a rule
  about comments; the other two pages' clears when none of their items is marked
  sent. One store would hold two rules.
- **A worktree removed during the log reads leaves no note behind.** Why a Send
  sent nothing is kept only for a listed worktree, or one made again at that
  path would show it.
- **A Send whose file cannot be written answers `pr send` with the error's
  alert**, not with a refusal of its own: a request's alert is its answer
  (agents/command-line.md), and the app presents the write's error.
- **`review send` with a file it cannot write answers with the write's alert**,
  not "pane has no shell yet", and no window shows that alert.
- **A Send clicked as the picked agent exits, its pane still open, says its pane
  took no paste.** The shell left there was sent nothing, which is all that is
  known.
- **A script's `--to` naming a closed pane notes "The pane picked has closed"
  over the page's foot**, as a script's other misses are noted there. Telling it
  from the page's Send would need a flag.
- **A thread's comment text goes to the agent as written**, a bot's own headings
  included: escaping it would change the code it quotes, as
  files/review-comments.md settles for Review's comments.
- **Unproven: a failed log taking past the 30 s read timeout.** It would be sent
  with "did not answer in time" as its caveat. No log here has come close.
- **Unproven: a thread on removed lines, or on several, is labelled by one line
  number.** GitHub's `line` may be the base file's for a removed line, and a
  range shows its last line; the quoted hunk still places it. Asking for
  `diffSide` and `startLine` would say more.
- **`pr send` off the page sends checks with no word of a threads read that
  failed**: one kind's failure should not hold back the other, as on the page.
