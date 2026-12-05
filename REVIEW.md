# Review instructions

## Severity

- Critical: crashes, data corruption.
- High: wrong data shown or saved.
- Medium: race conditions, glitches, display issues.
- Low: rare or unlikely bugs, outdated or stale comments.
- Performance: slow code, duplicate or uncached calls.
- Docs: outdated files in `Docs/`.

Critical to Medium need a concrete failure: input or state, wrong result, and
the test that would show it. Otherwise it is Low. A missing test, duplicated
logic or a weak name is at most Low. Report every finding; none is capped.

## Settled before you raise it

Before reporting a rename, move, split, helper merge or change of approach:

- Read the area's `Docs/design/` file ([Docs/DESIGN.md](Docs/DESIGN.md) says
  which). Never re-raise its "Reviewed and left as is" or "Asked both ways".
- Run `git log -S'<name>'` and `git log --diff-filter=R --name-status -M`.
  Undoing an earlier choice is marked REVERSAL, with a reason that commit
  lacked: the code around it moved, its reason lapsed, or a measured cost. Not
  taste.

## Words already chosen

Flag code that strays from these; never propose changing them.

- `update…` pushes app state out, `refresh…` re-reads from outside the app,
  launch-time file writes are `write`.
- Menu gates `can…`, take-downs `dismiss…`, dialog answers `answer…`,
  command-line handlers `replyTo…`, `Pending*` dialog buttons `confirmLabel`.
- Change arrows `step`; "move" is reordering, "jump" a far scroll.
- "Handoff" sends to an agent, `handOver` passes to the helper, "Step" is every
  process phase.
- `Fake*` test doubles, `Null*` null objects, `*Modifier` view modifiers,
  `*Caption` settings captions, `*Info` (i) strings.
- Shared controls take `palette: AreaPalette`, not theme and section.
- A new error type only wraps a caught `underlying` error; the app's own
  failures are `PresentedError` cases.
- Network code in AppCore `Network/` only.

## Do not report

- Splitting `WorkspaceStore.swift`.
- Inlining a forwarding helper that saves two callers a guard; flag one only
  with one caller or an unguarded one-expression body.
- Moving a file because one concern calls it; generic extensions stay in
  `Support/`.
- Cutting the Svelte and HTML highlighting beyond Zed's (block heads,
  `style=`/`on…` injections, character references). Its bugs still count.
- Making `AppModel` non-generic.
- Merging `nonEmpty`, `nonBlank` and `trimmedOrNil`.
- Replacing a hand `min(max(…))` with `clamped(to:)` where the range can be
  empty or the value NaN.
- Without a measurement at real scale: `isStatusWanted`'s board clause per
  keystroke, quadratic `releaseHiddenFileTabs` and `noteFileTabChanges`,
  `DiffGutterView.preferredWidth` per layout, `GhosttyUserConfig.base()` reads
  per activation.
- Missing features that are queued issues (`enhancement`, `packaging`) or
  declined: per-turn checkpoints or rollback, one prompt to several agents, a
  prompt queue, issue-tracker integrations, editing in file tabs, anything an
  agent CLI does.
- Formatting and lint.
- `Package.resolved`, `ThirdParty/ghostty/`, `Licenses/`,
  `THIRD-PARTY-NOTICES.md`, and the hook captures under
  `Tests/MultishellAppCoreTests/Fixtures/`, which are never hand-edited.

## Always flag

- A new patch under `ThirdParty/ghostty-patches/`; ask for a host-side fix
  through the embedding API or a costed option in `Docs/`.
- "needle" anywhere; find bar: find text, sidebar filter: search text, test
  data: `marker`.
- A new copy of `partitioningIndex(where:)`, `AsyncSemaphore`, `AtomicFlag` or
  `utf16Slice`.
- `isExecutableFile` in `Sources/`; use `FileManager.isRunnableFile(atPath:)`.
- `take…` on an observed dictionary that removes before reading.
- Undoing a measured performance choice: one `Query.captures` cursor across the
  kept ranges, the atomic `(?>…)` groups in the Svelte attribute regex, stored
  `Worktree.id` and `Project.id`, dropping rather than cancelling a started
  Files panel tree build, the switcher and `orderedWorktrees` reading observed
  properties into locals once per list.
- A test whose path can reach `NSWorkspace.shared.open`; route to fakes and give
  scratch files an extension such as `.txt`.
- A test or script writing `~/.claude`, `~/.codex`, `~/.gemini`, `~/.copilot`,
  `~/.config/opencode`, shell rc or history, or
  `~/Library/Application Support/Multishell`.
- `Helper+DebugScreenshotTests` moved to `Scratch.remove`: an empty path there
  deletes the repo.
- `Docs/` text that restates mechanism, file trees or test assertions.
