# Building locally

## Requirements

- **Rust**, at the `rust-version` `Cargo.toml` names or newer.
- **Zig 0.17**, which `libghostty-vt`'s build script compiles Ghostty's VT
  library with.
- **On a Mac, Xcode at the floor COMPAT.md names and its Metal toolchain**
  (`xcodebuild -downloadComponent MetalToolchain`): GPUI compiles its shaders as
  it builds.
- **git on PATH**, and **prettier** for Markdown.

## Build and run

- **The Makefile is the entry point.** `make run` starts the bare executable,
  which has no icon and no bundle id.
- **`make app` and `make release` build the bundle** into
  `target/bundle/debug/Multishell.app` and `target/bundle/release/`, always
  under this tree's own `target`, whatever `CARGO_TARGET_DIR` says.
- **`make install` builds the release bundle and puts it in `INSTALL_DIR`**,
  `/Applications` unless told otherwise. It copies beside the installed app and
  then swaps the two, so a copy that fails leaves what was there.
- **Bundle builds of one tree run one at a time**, under a lock file in
  `target/bundle/`. Two at once would empty each other's bundle. The install
  copy runs under the same lock.
- **`make clean` is `cargo clean` on this tree's `target`**, bundles included.
  Cargo refuses a folder with no manifest, so a wrong path removes nothing.
- **`make signing-identity` is for once per Mac** (design/signing.md). Without
  its certificate a bundle is signed ad hoc, and macOS asks for each permission
  again after a rebuild.
- **`MULTISHELL_SIGN_IDENTITY` names another certificate**, for the build and
  for `make signing-identity` alike, and `-` signs ad hoc without reading the
  keychain.

## What a bundle says about itself

- **The short version is three integers**, the only form Apple's key takes: a
  `vX.Y.Z` tag on HEAD, else the commit's date. An rc tag on the same commit is
  passed over, where `git describe` picks it when annotated.
- **The build number is the commit count**, and `MultishellCommit` names the
  commit, with `-dirty` for a modified tree, so a bug report says what was
  installed.
- **The build sees the same values** as `MULTISHELL_VERSION` and
  `MULTISHELL_COMMIT`, Linux having no Info.plist to read them from.
- **A debug bundle has its worktree's name**, in `MULTISHELL_VARIANT` as it
  compiles and in its bundle id: `io.multishell.app.debug.NAME`, or
  `io.multishell.app.debug` from the main checkout. Its state file and socket
  are its own too (state-on-disk.md).
- **The language list comes from `crates/multishell/locales/`**, which is what
  makes a language pickable in System Settings.
- **The Info.plist template's substitution is bash's own**, so a value may hold
  a newline or an ampersand unescaped. The replacement is quoted because bash
  5.2 and later read an unquoted `&` as the placeholder, and the assignment is
  not, because 3.2 then keeps the quotes.
- **The script refuses a binary that links a library macOS does not ship**: one
  found in Homebrew at build time is missing on every other Mac, where the app
  would not start.

## Tests

- **`make test` runs the suites in a write sandbox** through `sandbox-exec`. A
  bare `cargo test` has none, so run the tests through make. Without
  `sandbox-exec`, `make test` runs the suites unconfined.
- **It compiles first, outside the sandbox**, and then runs offline.
- **`crates/multishell-packaging/tests/bundling.rs` tests the bundling script's
  functions** over scratch folders. No test builds a bundle or installs one.
