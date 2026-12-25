# How strict the compiler and the lints are

The lints are in the workspace's `Cargo.toml` and apply to every crate.

- **A warning fails `make lint`**, which runs `cargo fmt --check` and clippy
  over every target with `-D warnings`. A plain `cargo build` only prints it, so
  a half-finished edit still builds.
- **`unwrap`, `expect`, `panic!`, `unreachable!`, `todo!` and `unimplemented!`
  are denied**: a panic in the app can take every terminal in the window with
  it, and one in a host's daemon every shell there. Return early, or make the
  type say the value is there.
- **Tests may use the first three**, since a panic is how a test fails.
  `clippy.toml` allows them in a `#[test]` and in a `#[cfg(test)]` module only.
  A file in a crate's `tests/` folder and `multishell-test-support` count as
  neither, so each opens with its own `#![allow(...)]`.
- **`unsafe` is denied everywhere but in the files unsafe-code.md lists**, each
  with `#![expect(unsafe_code, reason = "...")]`. `undocumented_unsafe_blocks`
  asks each block for its `// SAFETY:`.
- **Write `#[expect]`, not `#[allow]`, for a lint you mean to break.** An
  `expect` whose lint no longer fires is itself a warning, so it goes when its
  cause does. Give the reason, above all for a field or variant only one system
  uses. Clippy's `allow_attributes` denies the other on an item, and passes a
  file's or a crate's `#![allow]`.
- **`unreachable_pub` denies a `pub` no other crate can reach**, for which
  `pub(crate)` is meant. It says nothing of one that can be reached and is not.
- **`dead_code` is checked one system at a time.** Code only macOS calls is dead
  on Linux, and `make lint` on a Mac does not see it.
  `cargo check --target aarch64-unknown-linux-gnu -p <crate>` does.
- **`make lint` runs clippy twice, with the tests and without.** With them each
  crate has its `test-support` feature, which leaves `multishell-platform`'s
  real calls out and hides an import that only the feature uses.
- **shellcheck reads every script under `scripts/`**, in `make lint` where it is
  installed. CI's Linux image has it, so a Mac without it learns there. The
  shell integration is left out: shellcheck reads no zsh or fish, and what it
  says of the bash is wrong there. Its tests run it in real shells.
- **`too_many_arguments` is expected on the function, not raised in
  `clippy.toml`**, so each function that takes more than seven is a choice
  someone made.
- **CI takes the newest stable Rust**, whatever `.tool-versions` names, and
  `rust-version` is only the oldest that builds. So a newer clippy can fail a
  tree that was clean. Fix what it finds.
- **There are no limits on size or complexity.** Whether a module holds one
  concern, as CLAUDE.md asks, is judged by a reader.
- **Enum cases are alphabetical unless the order means something**: what a
  picker, the board or the helper's usage lists, the order stages run in, or a
  level's mildest to worst. Nothing checks it. Where a list is drawn from the
  enum, its `ALL` is derived, in the order of the cases.
