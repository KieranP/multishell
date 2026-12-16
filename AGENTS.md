# Multishell, for agents

An index. Pull in the file you need; do not read them all.

The app is being rewritten in Rust with a GPUI window, for macOS and Linux.
[PORT.md](PORT.md) says how to pick the work up;
[Docs/develop/rust-port.md](Docs/develop/rust-port.md) says what binds the
rewrite and what is open. Read it before anything else.

- Before changing code in an area, read the `Docs/design/` file that covers it;
  the table in [Docs/DESIGN.md](Docs/DESIGN.md) says which. What it says a user
  sees binds. Its engineering choices are open until the Rust feature lands and
  the file is rewritten to match.
- Commit only when the user explicitly asks.
- No code comment exceeds two lines. Where more is needed, add it to a file
  under `Docs/design/` or `Docs/develop/` and refer to it from the comment.
- No file under `Docs/` exceeds 300 lines. One that would becomes a folder of
  files named for their concerns, each listed in the index table.
- When fixing a bug, write a failing test first where practical, then fix it.
- Visibility starts private. `pub(crate)` for another module, `pub` only where
  another crate reads it.

## Code design rules

- No `unwrap`, `expect`, `panic!` or `unreachable!` outside tests; `make lint`
  denies them.
- `unsafe` only where there is no safe way at all, in a file of its own, made as
  safe as it can be against crashes and memory corruption. `make lint` denies it
  anywhere else. Docs/develop/rust-port.md says how such a file is written.
- A module holds one concern and is named for it. Split it when it holds two.
- Names say what a thing is or does, in full words. A name never promises more
  or less than the code does.
- One word per concept across a module and its siblings, and no word for two
  concepts: "collapsed" for a chevron, since "folded" already means case
  folding.
- A bool reads as a claim: `is_retryable`, `shows_bands`.
- A decision a view makes is a plain function over plain values in its feature's
  module, tested there. The view renders the answer.
- A measurement two views share is one named constant or function, never a
  formula copied between them.
- A rename never changes a persisted key; `#[serde(rename)]` keeps the old one.
- No dead code and no copies of a helper; reuse the one there is.
- Comments only say why. Delete one that restates the code or names the wrong
  line.
- A test's name is a sentence about behaviour, and its assertions must reach the
  path that name claims.

## Where the rest is

- [TODO.md](TODO.md) lists what is done and what the port still needs. Update it
  as work lands.

- [Docs/DEVELOP.md](Docs/DEVELOP.md) indexes `Docs/develop/`. The Rust port's
  files there are current; the rest describe the Swift build until rewritten.
- [Docs/DESIGN.md](Docs/DESIGN.md) indexes `Docs/design/`: what the app does and
  why.
- [REVIEW.md](REVIEW.md) says what a code review flags, skips and treats as
  settled. Read it before reporting any review finding.
