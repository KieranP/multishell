# Test conventions

How a test here is written. Why each rule the tests hold exists is in `design/`.

## Where a test goes and what it is called

- **A test sits in the file it tests**, or in a crate's `tests/` folder where it
  runs the built program or the crate's public API end to end. A module of tests
  in a file of its own is named `tests` or `<subject>_tests`, so a folder's list
  tells it from code.
- **Its name is a sentence about behaviour**, and the assertions must reach the
  path that name claims. No comments: the name says it. The exception is why a
  stub answers as it does.
- **What several crates' tests share is in `multishell-test-support`**, and what
  one crate's do is in a `test_support`, `test_repository` or `support` module
  of its own. Look there before writing a harness.
- **See the test fail first**, and read the failure. A `TESTS=` filter that
  matches nothing passes.

## Never the account's own things

- **No test writes outside the build tree and the temporary directories.** A
  suite once took the Claude hooks out of the developer's own settings, and an
  interactive shell rewrote their zsh history. `make test`'s sandbox stops such
  a write on macOS only, and a bare `cargo test` has none, so name every file a
  test writes.
- **No test reads the account's shell startup files.** A hook test was stopped
  by its timeout while a loaded machine was still in `.zshrc`, and the output it
  checked was that file's noise. A shell is started with
  `scratch_home_environment`, and a session of a daemon with `launch_in`.
  `scripts/without-login-shell.sh` gives `make test` a `$SHELL` that is no
  shell, for anything missed.
- **Every shell gets an empty `HISTFILE`.** With one exported, an interactive
  bash appended the tests' commands to the developer's history, and ksh rewrites
  the file.
- **No test reaches past this machine.** `make test`'s sandbox refuses a
  connection to any other on macOS only. macOS looks a name up in a process of
  its own, and the web view connects from one, so neither is stopped.
- **No test opens a URL, an editor, Finder or another app, posts a banner, or
  asks for a permission.** Put a fake behind the call in `multishell-platform`,
  as `opened_urls_for_test` does.
- **No test moves anything to the account's Trash**, which macOS uses whatever
  `HOME` says. A workspace trashes removed worktrees unless told otherwise, so
  make one through the app's `test_support::scratch_project`, which turns that
  off.
- **No test writes the clipboard or the drops directory of the machine.** GPUI's
  test platform has a clipboard of its own.
- **A helper that could reach an app is given a socket nobody listens on**, in
  `MULTISHELL_CONTROL_SOCKET` and `MULTISHELL_SOCKET`. Without them a debug
  helper asks the debug build's socket in the account's state folder, which the
  developer's own app may hold. The CLI's `tests/support` does it for every run,
  so a usage error that stops being one fails the test instead.
- **Every scratch directory, socket and child goes with its test.** Hold it in a
  guard that cleans up when dropped, so a failed assertion cleans up too. A
  folder made unreadable is held by `set_mode_until_dropped`, or the scratch
  directory around it cannot be removed.
- **A scratch directory's path holds no link**, as git and `pwd -P` name it, so
  no test resolves one. A test of a link makes its own. One a socket is bound in
  is a `short_scratch_dir`.

## Real programs over fakes

- **Git behaviour goes against a real repository**, from `test_repository`,
  whose git reads no config of the account's, or a global commit signing asks
  for the key once a commit. `make test` keeps that config from the app's own
  git too, as a `push.default` of the account's made a push test pass for the
  wrong reason. A fake git is only for what the real one cannot do on demand,
  and a parser gets fixture text, odd lines included.
- **The test git has automatic maintenance off.** A commit starts it detached,
  and it pruned a half-made `.git/worktrees` under a later step of the same
  test.
- **`gh` and `circleci` are always fakes**, scripts in a folder of the test's
  own, since the real ones would read the developer's account. Output copied
  from a real run has its names and ids replaced.
- **A bash behaviour runs under every installed bash.** macOS has 3.2 and a
  newer one differs in `$!`, `wait` and, from 5.3, how the PIPE trap is read.
  The Linux container has a 5.
- **A fish behaviour runs where there is a fish**, and a shell a machine lacks
  drops its cases rather than failing them. macOS ships none, so a change to the
  fish scripts is tested in the Linux container or with Homebrew's.
- **The OpenCode plugin is run, under node**, as a test of its source passes
  whatever it was rewritten to. A machine without node skips those tests, which
  still count as passed, so look for "skipped: no node" after changing it.
- **An interactive shell starts through `detached_output`**, in a session of its
  own. Under the terminal a bare `cargo test` runs in, a shell outside the
  foreground group stops itself on SIGTTIN, and nothing then ends it.
- **An environment variable the code reads from its own process is set by
  running the test again**, in a second process, with `rerun_holding`. Setting
  one in a running process is `unsafe`, and the other tests share it.

## Captured Claude hooks

- **Claude's subagent hooks replay from captured runs** in
  `crates/multishell-daemon/src/sessions/agent_states/tests/claude_hook_captures`,
  through `claude_capture.rs` beside it. Hand-written payloads held only the
  order we expected. Claude sends SubagentStop at every pause of a subagent as
  well as its end, still so in 2.1.337, and each hook is its own process, so one
  run logged the main agent's prompt from a hand-back before the stop of the
  worker that handed back. The 2.1.292 runs stay: they hold kills and chains no
  later run repeats.
- **A 2.1.337 capture carries Claude's OSC 7501 reports too**, a line each as
  `{"osc7501":{"state":…,"id":…,"app":…}}` in the order they reached the
  terminal, so a test replays it under a hold or, without those lines, on hooks
  alone. The reports come from a pty proxy that answers Claude's `?` query.
- **A capture is one payload a line**, cut to the fields the helper reads, the
  transcript path left as `TRANSCRIPT` and each `meta.json` written after the
  worker's first start, as Claude writes it. Capture a new run with
  `claude --settings` naming a hook that appends its stdin to a file, never the
  user's own settings. It appends under `lockf`, as two hooks at once
  interleaved a line.

## Evidence over a clock

- **Wait for a state, then assert**, with `poll_until`, or `poll_until_async` in
  an async test. A fixed sleep fails on a loaded runner and wastes time on a
  quiet one, and a bare loop hangs the whole run if the state never comes.
- **A bound that is left tells one outcome from another**, not a fast machine
  from a slow one: the child sleeps far longer than the bound, so what fails it
  is the stop never arriving. Never size one to a measured figure plus headroom.
- **Read concurrency off what the children recorded about each other**, not off
  how long the batch took.
- **A test that reads something process-wide is reading the other tests too**:
  open descriptors, child counts, CPU time. cargo runs a crate's tests as
  threads of one process. Use `rerun_holding` with no variables for a process to
  itself, or take the lowest of several samples.
- **Never hand code a pid the test has reaped.** It can go to another test's
  child, which a stop would then hang up. `i32::MAX` is past any a kernel gives
  out.
- **A fake program waits on a file with `shell_wait_for`**, which gives up after
  30 seconds, or one its test left behind spins for good. The test then waits
  for the program to go before it drops the folder that file is in.
- **A fake that holds only its first call claims it with `mkdir`**, never a test
  for a file and then a `touch`: two reads under load both passed the test
  before either touched, and the run hung.
- **Timings are measured, not asserted.** A test that prints one is `#[ignore]`
  with the reason and the command that runs it.

## Views

- **A decision a view makes is tested as a plain function**, with no window.
- **What needs a window runs under `gpui::TestAppContext`**: sizes, focus, keys
  and what a screen reader is told. Call `run_until_parked` in place of a wait,
  and `advance_clock` for a timer.
- **It measures text with a stand-in font**, every glyph one width. A test of
  where real text wraps or ends is a macOS one with `AppleTextSystem`.
- **Pixels are read on macOS only**, through `HeadlessAppContext` and
  `MetalHeadlessRenderer`, as `terminal_pane/tests/drawn_pixels.rs` does. Keep
  to what only pixels show, such as a cell's colour under an image.
- **A pane in a test shows `/bin/cat`** or a script of the test's, never the
  account's shell.
- **Words are checked from the source.** `words.rs` reads every `t!` call and
  the catalogue, so a key with no entry, an entry nothing asks for and an
  argument named wrongly each fail (design/translation.md). It sees only a key
  written as a literal.
