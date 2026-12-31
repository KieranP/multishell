# Review instructions

## Severity

- Critical: crashes, data corruption.
- High: wrong data shown or saved.
- Medium: race conditions, glitches, display issues.
- Low: rare or unlikely bugs, outdated or stale comments.
- Performance: slow code, duplicate or uncached calls.
- Docs: outdated files in `docs/`.

Critical to Medium need a concrete failure: input or state, wrong result, and
the test that would show it. Otherwise it is Low. A missing test, duplicated
logic or a weak name is at most Low. Report every finding; none is capped.

## Settled before you raise it

Before reporting a rename, move, split, helper merge or change of approach:

- Read the area's `docs/design/` file ([docs/DESIGN.md](docs/DESIGN.md) says
  which). Never re-raise its "Reviewed and left as is" or "Asked both ways".
- Run `git log -S'<name>'` and `git log --diff-filter=R --name-status -M`.
  Undoing an earlier choice is marked REVERSAL, with a reason that commit
  lacked: the code around it moved, its reason lapsed, or a measured cost. Not
  taste.

## Words already chosen

Flag code that strays from these; never propose changing them.

- `update_…` pushes app state out, `refresh_…` re-reads from outside the app,
  `write_…` writes a file.
- Menu gates `can_…`, take-downs `dismiss_…`, dialog answers `answer_…`, a
  dialog's button `confirm_label`.
- Change arrows `step_…`; "move" is reordering, "jump" a far scroll.
- "Handoff" sends to an agent, "Step" is every process phase.
- `Fake*` test doubles.
- "Daemon" is the process that owns the terminals, "helper" the `multishell`
  command, "host" the machine a daemon runs on.
- Code that reaches the network lives in `multishell-webview` alone. The rest
  goes through `gh`, `circleci`, `git` and `ssh`.

## Do not report

- Inlining a forwarding helper that saves two callers a guard; flag one only
  with one caller or an unguarded one-expression body.
- Moving a file because one concern calls it.
- Cutting the Svelte and HTML highlighting beyond Zed's (block heads,
  `style=`/`on…` injections, character references). Its bugs still count.
- Merging `trimmed_or_none` and `trimmed_of_all_whitespace_or_none`.
- Replacing a hand `max(…).min(…)` with `clamp` where the range can be empty:
  `clamp` panics there.
- An `unsafe` file that docs/develop/unsafe-code.md lists, for being unsafe. Its
  soundness still counts.
- Missing features that are queued as issues (`enhancement`, `packaging`), or
  declined: per-turn checkpoints or rollback, one prompt to several agents, a
  prompt queue, issue-tracker integrations, editing in file tabs, anything an
  agent CLI does.
- Right-to-left text, or keyboards and input methods other than English ones:
  neither is supported for now.
- Formatting and lint.
- `Cargo.lock`, `licenses/` and the captured agent payloads in the tests, which
  are never hand-edited.

## Always flag

- "needle" of ours anywhere; find bar: find text, sidebar filter: search text,
  test data: `marker`. `libghostty-vt`'s own method is called that.
- `unsafe` outside a file of its own, or in one docs/develop/unsafe-code.md does
  not list.
- A blocking read, a `git` run or a lock held across one on GPUI's main thread.
- A wire change in `multishell-daemon`'s `protocol/` or `control/` without a new
  `PROTOCOL_VERSION`.
- A renamed persisted key without `#[serde(rename)]`.
- A `HashMap` written to a state file, whose order changes each save.
- A view that reads state whose changes notify nothing it is drawn from: a
  cached view then keeps its last frame.
- A test whose path can open a file, folder or URL on the desktop; route it to
  fakes and give scratch files an extension such as `.txt`.
- A test or script writing `~/.claude`, `~/.codex`, `~/.gemini`, `~/.copilot`,
  `~/.config/opencode`, `~/.ssh`, shell rc or history, or the app's own state
  folder.
- A test that reads or writes the real clipboard, asks for a permission or
  reaches the network.
- `docs/` text that restates mechanism, file trees or test assertions.
