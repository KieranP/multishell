# Verifying a change

## Before you say something works

- **Run `make format`, `make lint`, `make test` and `make build`.** All pass, no
  warnings. A change to the bundle or the scripts that make it runs `make app`
  and `make release` too.
- **`RANDOM_SEEDS=5000 make test TESTS=random` tries that many seeds** in the
  tests that make random changes, after work on the store or its repair. A
  failure names its seed: add it to the test's own.
- **`make test TESTS="name other_name"` runs the tests whose names contain one
  of them.** A name that matches nothing still passes, so read the count.
- **A failing test binary does not stop the run.** Cargo lists the failed
  binaries at the end, so one run shows every failure.
- **A change to the daemon, the shells or `multishell-platform` runs on Linux
  too**, through `scripts/linux-run.sh make test` (macos-and-linux.md).

## Driving a debug build

- **The command line drives a running copy without a click**, from opening tabs
  and typing in a pane to reading Debug Info and writing a screenshot;
  `multishell help` lists it. Each helper drives only its own build's app, so
  call `target/debug/multishell-cli`, or the bundle's
  `target/bundle/debug/Multishell.app/Contents/Helpers/multishell`. The
  `multishell` on PATH belongs to whichever build installed it.
- **`multishell info` lists what is up**: an alert or a dialog stalls a script
  that cannot click, and `multishell ui dismiss` cancels the topmost.
- **Look with `multishell debug screenshot`**, which writes a new PNG and prints
  `{"path": …}`, then read it. The app draws it itself, terminals included, and
  needs no permission. `--settings` takes the Settings window, which
  `ui show settings --page PAGE` turns to each page.
- **Run it against a scratch home, never the account's.** A launch writes the
  state directory and points the hooks' helper link at itself. Set `HOME` and
  `CFFIXED_USER_HOME` on the app and on every helper call: Foundation reads the
  second. Linux also reads `XDG_DATA_HOME`, which must be unset or scratch.
- **Start it under `env -i`** with those two, a `TMPDIR`, `HISTFILE=` and a
  `SHELL` and `PATH` of your choosing. Panes start that `SHELL` with the app's
  environment, so with `SHELL=/bin/sh` nothing of the account's startup files or
  history is read. Without the scratch home, whatever you type into a pane
  reaches the account's history.
- **Keep that home's path short**, such as a folder in `/tmp`: the socket is
  under it, and macOS allows a socket path 104 bytes.
- **Launch the binary itself**, not `open` or `multishell open`: LaunchServices
  passes no environment. Wait until `multishell info` answers, and end with
  `multishell quit --force`.
- **Give it `MULTISHELL_UNATTENDED=1`**, or its window takes the keyboard from
  whoever is at the machine. helper.md has the other variables.
- **Turn `trashesRemovedWorktrees` off first** where a run removes worktrees.
  macOS uses the account's Trash whatever `HOME` says.

## What you cannot verify

- **You cannot drive the desktop.** No Apple events, no synthetic clicks or
  keys, no screen recording. Do not try, and do not ask for those permissions.
  The command line and its screenshots are the way in.
- **An unattended window on macOS is never shown.** What depends on being in
  front or on a real display stays unseen: full screen, focus coming and going,
  the frame rate, the pointer's shape.
- **What macOS draws is in no screenshot**: the menu bar, a system alert, a
  banner, the Dock badge, and the title bar's three buttons.
- **A test can lay a view out with no window on screen**, through
  `gpui::TestAppContext`, for sizes, focus and what a screen reader is told. It
  measures text with a stand-in font unless the test asks for the platform's.
- **A drag from another app, an input method and VoiceOver** need a person.
- **Otherwise say what is unverified** and leave the looking to the user. It
  takes no issue: whether a feature draws and works is checked by hand as it is
  built.
