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
- **`unsafe` is denied everywhere but in the files rust-port.md lists**, each
  with `#![expect(unsafe_code, reason = "...")]`. `undocumented_unsafe_blocks`
  asks each block for its `// SAFETY:`.
- **Write `#[expect]`, not `#[allow]`, for a lint you mean to break.** An
  `expect` whose lint no longer fires is itself a warning, so it goes when its
  cause does. Give the reason, above all for a field or variant only one system
  uses.
- **`dead_code` is checked one system at a time.** Code only macOS calls is dead
  on Linux, and `make lint` on a Mac does not see it. `cargo check --target
  aarch64-unknown-linux-gnu -p <crate>` does.
- **`too_many_arguments` is allowed on the function, not raised in
  `clippy.toml`**, so each function that takes more than seven is a choice
  someone made.
- **The toolchain is not pinned.** `rust-version` is only the oldest that
  builds, so a newer clippy can fail a tree that was clean. Fix what it finds.
- **There are no limits on size or complexity.** Whether a module holds one
  concern, as CLAUDE.md asks, is judged by a reader.
- **Enum cases are alphabetical unless the order means something**: what a
  picker, the board or the helper's usage lists, the order stages run in, or a
  level's mildest to worst. Nothing checks it. Such an enum usually has an `ALL`
  beside it that the list is drawn from.
