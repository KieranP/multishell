# The Rust port

The goal is a native, idiomatic Rust Multishell with the same window and the
same features as the Swift app, running on macOS and Linux. It is written fresh.
The Swift app says what the program does, never how to build it.

What binds is what a user sees and does, Swift-written state files loading
unchanged, and the helper's socket protocol. The engineering choices recorded in
`Docs/design/`, Docs/develop and the Swift code are open, and a choice is kept
only where its reason still holds for users. Each design file is updated as its
feature lands, to say what the Rust app does and why.

The Swift code is gone from this branch. Read it in the checkout of `main` at
`.worktrees/swift-reference`, or with `git show main:<path>`.

## Crates

The program is organised by what it does, not by Swift's five libraries.
Docs/develop/rust-daemon/overview.md says how the app and the daemon divide.

- `crates/multishell`: the GPUI app, a binary and a library of feature modules
  (workspace, sidebar, tabs, terminal views, panel, settings, theme, store,
  debug, words).
- `crates/multishell-daemon`: what runs on the machine a worktree lives on: ptys
  and sessions, git, files, agents and hooks, services, the helper's socket, and
  the protocol. No GPUI. The app runs it in-process for this machine.
- `crates/multishell-cli`: the `multishell` binary, the helper's requests and
  `multishell daemon` for a remote host.
- `crates/multishell-highlight`: tree-sitter highlighting and its grammars.
- `crates/multishell-webview`: a Markdown or SVG file as an HTML page, the
  fetching of its remote images, and the web view that draws it on a Mac. No
  GPUI.

- **The daemon and the helper never link GPUI**: hooks run the helper on every
  agent event, and a remote host may have no display.
- **Highlighting is its own crate** because it compiles 33 C grammars. Kept
  apart, an edit to the app never rebuilds them.
- **Everything else is a module.** A module splits into a crate only when build
  time proves it should.

## Decisions

- **GPUI for the window** (gpui.rs, the crate Zed extracted). It draws its own
  chrome, which the hand-drawn window chrome in design/appearance already
  assumes, and runs on macOS and Linux.
- **tokio for async below the views.** GPUI's executor drives the views; the app
  bridges to a tokio runtime the way Zed's `gpui_tokio` does. Nothing blocks a
  runtime thread: blocking file work goes to `spawn_blocking`.
- **No panics in our code, and `unsafe` only where there is no safe way at
  all.** Each start, pty and socket call goes through std, tokio, rustix or a
  crate with a safe API, so the unsafe lives in widely used dependencies.
  Nothing outside tests may `unwrap`, `expect`, `panic!` or `unreachable!`;
  workspace lints deny both. A file that holds an exception:
  - is small, holds only that system call, and is listed here with the safe ways
    that were tried;
  - allows `unsafe_code` for itself alone, and gives the rest of the code a safe
    function or type that cannot be misused, such as a guard that undoes its
    call when dropped;
  - makes one call to a block, under a `// SAFETY:` of at most two lines;
  - checks every pointer, length, status and thread the call relies on, and
    answers a failure with `None` or an error, never a crash;
  - is tested through its safe side, failures included.

  They are:
  - `platform/secure_event_input.rs`: Carbon's `EnableSecureEventInput` and
    `DisableSecureEventInput`. No crate on crates.io names either, GPUI does not
    call them, and the objc2 crates bind no Carbon. AppKit turns it on by itself
    only for a focused `NSSecureTextField`, which would take the keys from the
    pane.
  - `platform/standard_about_panel.rs`: AppKit's About panel with the commit
    beside the build number. objc2's safe `orderFrontStandardAboutPanel` takes no
    words of ours, CFBundleVersion allows digits and dots alone, and the options
    call is `unsafe` as nothing checks what its dictionary holds.
  - `platform/system_quit.rs`: `applicationShouldTerminate:` added to GPUI's
    delegate class, as the Dock and a log out ask nothing else. GPUI has no hook
    for it, and a delegate of our own would take its menus and quit from it. Drop
    it if <https://github.com/zed-industries/gpui/discussions/455> lands.
  - `platform/unheard_input.rs`: an AppKit event monitor, for what no view is
    handed. Every call to add one is `unsafe`, as its block returns a pointer.
  - the daemon's `resource_usage/macos/own_memory.rs`: `task_info` and
    `malloc_zone_statistics` about this process. libproc and sysctl say neither,
    and `mach2` binds them `unsafe` too.
  - `platform/signpost.rs`: the four calls behind C's `os_signpost_event_emit`,
    for a mark in Instruments. `signpost` writes kdebug codes, which carry no
    words; `apple-log` is safe, but builds a Swift package inside ours and few
    use it; the objc2 crates bind only the reading side of the log.
  - `multishell-webview`'s `web_view.rs`, `web_view/delegate.rs` and
    `web_view/image_tasks.rs`: a page in a `WKWebView` and its image requests,
    every call of objc2-web-kit being `unsafe`. `wry` is safe, but gives its
    script no world of its own, a page no base address and a navigation no word
    of whether a link was clicked.
  - `platform/web_page/native.rs`: the view handed to GPUI's `NativeView`, which
    takes a bare pointer and has no safe way in.
- **Programs start through `tokio::process`**: `pty-process` gives a session's
  program its own session with the replica as controlling terminal (setsid and
  `TIOCSCTTY` between fork and exec, no allocation), and `process-wrap`'s
  `ProcessSession` gives every other program a session of its own. std resets
  only the signal mask and SIGPIPE in the child, where our spawn reset every
  signal. Our code ignores no other signal, so a child inherits none.
- **A pty's open is tried up to five times on macOS's -6**: XNU's
  kernel-internal `EREDRIVEOPEN` reaches us from `openpt` or the replica's open
  in about one run in four of `tests/sessions.rs`, and opening again succeeds.
  It was the session launch flake, not `posix_spawn` after fork.
- **A child's exit is awaited, not waited on a thread**: tokio reaps it on
  SIGCHLD on macOS and through a pidfd on Linux. A child let go of unawaited is
  reaped by tokio when it ends.
- **The macOS process table comes from `sysinfo`**: Darwin's sysctl and libproc
  reads have no safe binding in libc or rustix. The debug tools' own readings
  come from `libproc` and `sysctl`, as sysinfo has no footprint, wakeups,
  threads or memory regions. `libproc` runs bindgen, so a macOS build needs the
  libclang that comes with Xcode or its command line tools.
- **Fluent for user-visible words**, in the app's `words` module, looked up by
  key at the call site. The helper speaks English, as design/translation.md
  says. Counted forms are Fluent plurals. design/translation.md's rules hold
  otherwise.
- **Paths are `PathBuf`, durations `std::time::Duration`.** `url::Url` only for
  real URLs.
- **Errors are typed**, one `thiserror` type per failure a caller tells apart.
  `Display` is the log's form; what the user sees still comes from the
  catalogue.
- **Linux equivalents** of the Darwin reads: `/proc` for the process table,
  arguments, usage and descriptors; PSI (`/proc/pressure/memory`) for memory
  pressure; `MSG_NOSIGNAL` where macOS sets `SO_NOSIGPIPE`; XDG directories
  where macOS uses `~/Library`. A Linux reading that has no equal (the GPU
  ledger) answers `None` rather than a guess.
- **libghostty-vt for the terminal**, through the `libghostty-vt` crate
  (libghostty-rs) pinned to a git rev at vt-1.0.2, with our own GPUI renderer,
  input mapping and pty. libghostty's embedding API is macOS-only. vt 1.0 has
  OSC 7501, per-terminal memory, OSC 133 marks, Kitty keys, find and paste
  safety built in, so patches 0004 to 0007 go and Ghostty's VT behaviour stays.
  `alacritty_terminal`, as Zed uses it, would need a fork for 7501 and 133.
  Cost: we own what Ghostty's app layer did, and every build needs Zig 0.17.
  Each pane runs its own libghostty-vt, made from the daemon's snapshot and then
  fed its stream.
  Glyphs paint one per cell: GPUI's line layout spaces by the font's 7.8 pt
  advance and drifts off Ghostty's whole-pixel 8 pt cells.
- **Window shortcuts add Shift off macOS** (Ctrl+Shift+T, W and Q; Ctrl+Alt+W
  closes the tab), as Ghostty's Linux keys do, since GPUI binds before the pane
  sees a key and Ctrl+W and Ctrl+T belong to readline. Ctrl+Shift+W closes the
  pane and Ctrl+Alt+W the tab; Ctrl+Shift+D and Ctrl+Alt+D split; Shortcuts
  (design/shortcuts.md) lists the rest.

- **State lives where it did on macOS**,
  `~/Library/Application Support/Multishell`; Linux uses
  `$XDG_DATA_HOME/multishell`, one folder for state, themes and socket. A debug
  build's variant comes from `MULTISHELL_VARIANT` at compile time.
- **The state file is read and written by `multishell-core`**, below the daemon
  and the app. Settings are typed: a wrong `appearance` or `worktreeDefaults`
  fails the file and repair takes over, as Swift's did; any other setting of the
  wrong type reads as its default and costs only itself. Every setting is
  written back, so a file Swift wrote saves byte for byte.
- **Written files are 0666 less the umask**, as Swift's were, not a temporary
  file's 0600, so a `.multishell.json` in a repository reads for others. A file
  already there keeps its own mode, as Swift's atomic write kept it.
- **Path ids are composed (NFC) on macOS**: Foundation wrote decomposed paths,
  git prints composed ones and APFS treats both as one name. A name hashed from
  a Swift-era path, such as a review file's, uses the decomposed spelling. Linux
  leaves path bytes alone.
- **Persisted JSON is written by our own encoder**, byte-identical to Swift's
  `JSONEncoder` (key order, `" : "`, number spelling), so a committed
  `.multishell.json` diffs cleanly and socket lines match. Swift's enum shape
  (`{"case":{"_0":…}}`) stays the wire format.
- **Shell scripts, themes and the OpenCode plugin are embedded** with
  `include_str!`, not found on disk. The daemon writes the shells' startup files
  at each start into a folder only the user can enter, so a new build's scripts
  take over.
- **A session names its terminal `TERM_PROGRAM=ghostty`**, as Swift's did: the
  engine is Ghostty's, and the scripts write marks only where it says so.
- **The daemon owns a session's title, directory and state**, read from the
  marks its own libghostty sees, so a remote host's tabs work the same way. Each
  client says when it shows the session in a pane being looked at.
- **Words**: a Swift key `group.name` is the Fluent id `group-name`; arguments
  have names; no isolation marks. Tests read the `t!` calls from the source and
  check the catalogue against them. Report length limits count graphemes.
- **Our own controls, in the app's `components` module**, not gpui-kit's
  `gpui-base`: it builds on `gpui-pre`, a renamed snapshot whose types do not
  mix with crates.io `gpui`. Revisit if it moves to the `gpui` crate.
- **Chrome sizes are Swift's UIMetrics** at UI font size 13, in `metrics.rs`.
  The UI font is `.SystemUIFont` on macOS. On Linux GPUI maps that to IBM Plex
  Sans, so the app picks the first installed of Inter, Adwaita Sans, Cantarell,
  Noto Sans, Ubuntu and DejaVu Sans.
- **A window opens a point taller than asked on macOS 27**, so the app resizes
  it once after opening and a screenshot waits for that.
- **The system draws rendered pages** (owner's pick, 2026-12-17): WKWebView on
  macOS, the default browser on Linux. GPUI has no child view on Linux and
  WebKitGTK sits inside another toolkit's window under X11 alone, not Wayland.
  Blitz, a Rust HTML engine, was built as far as a drawn page and dropped: it
  lays out and paints only, so links, `<details>`, find, selection, zoom and
  screen reader text were ours to write and keep, and every style it gets wrong
  would be our bug.
- **Highlighting offsets are UTF-8 bytes**, as GPUI's are.
- **Every grammar is a Cargo dependency**, a crates.io release or a git rev, so
  the unsafe that loads its C is that crate's. Its binding must take
  `tree-sitter-language` or a `tree-sitter` range that takes our 0.25.10:
  `tree-sitter` `links` its C runtime, so a build holds one, and a binding on
  0.20 to 0.24 does not resolve. Git config and ignore files have no such
  binding and read as plain text.
- **The helper keeps Swift's wire format and words**: each line, reply, refusal
  and exit code is the Swift app's, so hooks and scripts written for it work
  unchanged. Docs/develop/rust-helper.md lists where it differs.
- **Screenshots ship in every build**, as Swift's did: macOS turns on gpui's
  `test-support` for `render_to_image` (offscreen Metal, so a hidden window
  shoots; it adds proptest and three small crates), and Linux reads X11 back
  with `GetImage`, as gpui has no Linux `render_to_image`.

## Conventions

- **Edition 2024, workspace lints.** `cargo fmt`, and
  `cargo clippy --all-targets -- -D warnings` clean, for every crate touched.
- **No panic outside tests, `unsafe` by the rule above.** A value that cannot be
  missing is typed so, or let-else returns; a lock takes its poisoned guard.
  Tests and `multishell-test-support` may `unwrap`, `expect` and `panic!`.
- **Visibility starts private.** `pub(crate)` for another module, `pub` only
  where another crate reads it; `unreachable_pub` finds the rest.
- **One concern a module**, named for its main type or job in snake_case.
  `foo.rs` beside a `foo/` folder, never `mod.rs`.
- **Tests sit in the file they test**, `#[cfg(test)] mod tests`, or in a crate's
  `tests/` folder when they run its public API end to end. Names are sentences:
  `a_line_split_across_appends_comes_out_whole`. Every Swift test's behaviour is
  ported; one for an Apple-only API gets a Linux twin or a
  `#[cfg(target_os = "macos")]`.
- **OS branches** (`#[cfg(target_os = ...)]`) only in the `process`, `platform`
  and `screenshot` modules and the daemon's system reads. A type with two
  implementations keeps one API and puts each in `macos.rs` and `linux.rs` under
  its module.
- **Comments say why, two lines at most**, as CLAUDE.md says.
- **No dead code, no stubs left behind, no copied helpers.**

## Safety while testing

- A test's shell runs with `HISTFILE=` and a scratch `HOME`, never the
  account's.
- No test writes to `~/.claude`, an agent's config, rc or history files, or the
  installed app's state.
- No test opens anything on the desktop or drives the GUI.

## Checking Linux

`cargo check --target aarch64-unknown-linux-gnu -p <crate>` type-checks the
Linux branches from the Mac. `Scripts/linux-run.sh cargo test -p <crate>` runs
them in a Debian container with zsh, bash, fish, tcsh, ksh, dash and git. Set
`MULTISHELL_TARGET_SUFFIX` to keep a second container's build apart.
