# How the work runs

- **In small slices, each working before the next.** A slice is done when it
  runs on macOS and Linux, lint and tests pass on both, and its views have been
  looked at.
- **Once the owner has asked for commits, commit each slice before starting the
  next**, with a subject tag: `[Feature]`, `[Bugfix]`, `[Refinement]`,
  `[Performance]` or `[Docs]`. Stage only the slice's own files, as other agents
  may have work in progress in the tree.
- **One agent per slice**, briefed with that slice alone. The lead reviews,
  checks both systems and commits. Agents never `git add`, commit or stash.
- **Each worktree builds in its own `target`**, never a shared
  `CARGO_TARGET_DIR`. Cargo names a workspace crate's artefacts alike in every
  worktree and judges freshness by file times, so a shared cache passed one
  tree's build off as another's.
- **One build at a time on an 18 GB Mac**, agents' and the container's included.
  Seven agents compiling at once used all its memory.
- **One Linux container at a time** (macos-and-linux.md): each is a VM with 8 GB
  of its own.
- **Leftovers are fixed, not filed.** TODO.md holds what is left, and a finished
  item comes out in the commit that lands it.

## Rules that came from incidents

- **Nothing writes to `~/.claude`, an agent's config, rc or history files, or
  the installed app's state.** A build under the installed app's bundle id
  writes the account's preferences, so a copy to launch gets an id of its own.
- **Never `git stash`**: every worktree shares one stack. Park work in a
  throwaway commit.
- **Commit signing goes through 1Password and fails while the screen is
  locked.** Leave the slice staged, note its tree with `git write-tree`, and
  commit when it works. Never turn signing off.
- **Never wait with a `pgrep -f` loop.** It matches its own command line and
  never ends.

build/verifying-a-change.md has the rules for running the app and its shells.
