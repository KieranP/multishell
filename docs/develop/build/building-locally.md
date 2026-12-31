# Building locally

## Requirements

- **Rust**, at the `rust-version` `Cargo.toml` names or newer.
- **Zig 0.17**, which `libghostty-vt`'s build script compiles Ghostty's VT
  library with.
- **`.tool-versions` names the Rust and Zig in use here**, for `mise install`.
  Zig's is the Linux image's, and a test fails where they differ. Rust's is what
  the tree was last built with: move it as a newer stable comes out.
- **On a Mac, Xcode at the floor COMPAT.md names and its Metal toolchain**
  (`xcodebuild -downloadComponent MetalToolchain`): GPUI compiles its shaders as
  it builds.
- **On Linux, the packages README.md's Install section lists**, and a Vulkan
  driver.
- **git on PATH**, and **prettier** for Markdown. **shellcheck** too, for
  `make lint` to read the scripts.

## Build and run

- **The Makefile is the entry point.** `make run` starts the bare executable,
  which has no icon and no bundle id. `make app` and `make release` build the
  bundle, on a Mac always under this tree's own `target`, whatever
  `CARGO_TARGET_DIR` says.
- **`make install` copies beside the installed app and then swaps the two**, so
  a copy that fails leaves what was there.
- **A debug build has debug info for our own crates only, and only lines.**
  libghostty's build script has Zig leave Ghostty unoptimized where Cargo wants
  debug info for it, and 2 MB of lines then took 28.7 s to parse, not 3 ms.
  `CARGO_PROFILE_DEV_DEBUG=full` gives a debugger our variables too.
- **The tests so run Ghostty without Zig's safety checks.**
  `LIBGHOSTTY_VT_SYS_OPTIMIZE=ReleaseSafe` builds it with them, to look into a
  crash there.
- **Builds of one tree run one at a time**, under a lock. Two at once would
  empty each other's folder.
- **`make clean` is `cargo clean`**, which refuses a folder with no manifest, so
  a wrong path removes nothing.
- **`make signing-identity` is for once per Mac** (design/signing.md). Without
  its certificate a bundle is signed ad hoc, and macOS asks for each permission
  again after a rebuild.
- **`MULTISHELL_SIGN_IDENTITY=-` signs ad hoc without reading the keychain.**

## On Linux

The bundle is laid out as the prefix it is installed in, `~/.local` unless told
otherwise, as `make install PREFIX=/opt/multishell`. scripts/linux-layout.sh has
the paths.

- **The app is in `libexec`, not `bin`.** `Multishell` and `multishell` are one
  file on a case-insensitive disk, which a Mac's checkout mounted in a container
  is. The helper keeps Cargo's name beside the app, where each already looks for
  the other, and the builds for remote hosts have a folder to sit in.
- **The link is relative**, so the folder can be moved or packed whole.
- **`Exec` is the app's whole path**, written again at install: a desktop
  session's PATH often lacks `~/.local/bin`. A package made from the folder has
  to rewrite that one line. A prefix outside `XDG_DATA_HOME` and `XDG_DATA_DIRS`
  shows no entry in any menu.
- **It has no `TerminalEmulator` category.** `xdg-terminal-exec` picks any entry
  with one as the terminal to run a command in, and the app would hand that
  command to its helper.
- **The licences are not in `share/multishell`**, which under `~/.local` is the
  app's state folder. Installing replaces the two `multishell` folders whole and
  touches nothing else it did not write.
- **A debug build's entry is `multishell.debug.NAME`**, its icon and the
  window's app id too, from `MULTISHELL_LINUX_APP_ID` as it compiles. A dock
  matches a window to its entry by that id, so a debug window never takes the
  installed app's place or badge.
- **`CARGO_TARGET_DIR` is followed**, unlike on a Mac: a container sharing the
  checkout builds in a folder of its own.
- **The binary needs the glibc of the machine that built it, or newer.** Nothing
  checks its libraries as `otool` does on a Mac.

## What a bundle says about itself

- **The short version is three integers**, the only form Apple's key takes: a
  `vX.Y.Z` tag on HEAD, else the commit's date. An rc tag on the same commit is
  passed over, where `git describe` picks it when annotated.
- **The build number is the commit count**, and `MultishellCommit` names the
  commit, with `-dirty` for a modified tree. The About panel shows both, so a
  bug report says what was installed.
- **The build sees the same values** as `MULTISHELL_VERSION` and
  `MULTISHELL_COMMIT`, Linux having no Info.plist to read them from.
- **A debug bundle has its worktree's name**, in `MULTISHELL_VARIANT` as it
  compiles and in its bundle id: `io.multishell.app.debug.NAME`, or
  `io.multishell.app.debug` from the main checkout. Its state file and socket
  are its own too (state-on-disk.md).
- **The Info.plist template's substitution is bash's own**, so a value may hold
  a newline or an ampersand unescaped. The replacement is quoted because bash
  5.2 and later read an unquoted `&` as the placeholder, and the assignment is
  not, because 3.2 then keeps the quotes.
- **The script refuses a binary that links a library macOS does not ship**: one
  found in Homebrew at build time is missing on every other Mac, where the app
  would not start.

## Tests

- **`make test` runs the suites in a sandbox** on a Mac, for their writes and
  connections. A bare `cargo test` has none, so run the tests through make.
- **No test builds the app or installs it outside a scratch folder.**
