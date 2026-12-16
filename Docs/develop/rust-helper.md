# The helper and its socket

The `multishell` command speaks the Swift app's socket protocol byte for byte,
so shell integration, agent hooks and the user's own scripts keep working
against the Rust app. The Swift app on `main` is the reference for every line
and exit code; where this build differs, this file says so.

## Where things are

- `crates/multishell-cli`: the binary. Argument parsing, help, refusal wording
  and the reports the shell integration and hooks send.
- `crates/multishell-daemon/src/helper_socket/`: the socket client and server,
  newline-framed JSON lines of at most 64 KB, and the socket's lock file.
- `crates/multishell-daemon/src/control/`: the wire types, `ControlRequest`,
  `ControlReply`, `ControlRefusal` and `SessionStateReport`, encoded as Swift's
  `JSONEncoder` did (sorted keys, `_0` for an unlabelled value, upper-case
  UUIDs).
- `crates/multishell/src/window_requests.rs`: the app's answers.

The helper links the daemon crate for these types, never GPUI, and builds to
about 3 MB.

## The binary's name

Cargo builds the helper as `multishell-cli`. macOS's default file system folds
case, so a `multishell` beside the app's `Multishell` in one target folder is
the same file, and whichever links last replaces the other. The shell
integration calls the helper by the path the daemon gives it, so the name does
not reach a user until packaging (step 19) installs it as `multishell`.

## Who answers what

- **The daemon** reads each line. A session report (`state`, `command-started`,
  `command-finished`, or a line `relay` reads from a bash shell) goes to the
  session whose pane id it names and changes its state; a report for no session
  changes nothing. Reports get no answer, as in Swift.
- **The app** answers a request: the daemon forwards it over the protocol to the
  client that last asked for window requests, and writes the reply back to the
  helper. With no app connected the helper gets `noWindow`. A helper that hangs
  up first is told to the app as withdrawn, which stops a `worktrees add`: the
  hook or `git worktree add` running then, or the next one where none is. A
  `worktrees update` stops once its fetch ends, before git writes to the branch,
  and a `pr send` or `ci send` wherever it is before its paste.

The requests in this build are `open`, `info`, `quit`, `window` `size`,
`full-screen`, `sidebar-width` and `panel-width`, `debug screenshot` (window,
one pane or `--settings`), `tabs` `list`, `open`, `open-file`,
`open-all-changes`, `show`, `select`, `close`, `move`, `rename`, `resize`,
`clear-status`, `step` and `find`, `panes` `split`, `select`, `close`, `type`,
`paste`, `key`, `show`, `read`, `wait`, `find` and `clear-status`, `config
global` `list`, `get` and `set`, `config project` `list`, `get` and `set`,
`projects` `list`, `add`, `remove`, `move`, `expand`, `collapse`,
`expand-hidden`, `collapse-hidden`, `refresh` and `fetch`, `sidebar list`, `ui
filter`, `worktrees` `list`, `add`, `remove`, `update`, `show`, `rename`,
`auto-rename`, `select`, `hide`, `unhide`, `clear-status` and `resize-groups`,
`actions` `list` and `run`, `board list`, `ui show` and `ui hide` (`board`,
`all-terminals`, `settings` and `project-settings`, with `--page`), `ui show`
`pull-request` and `ci`, `ui menu`, `ui switcher`, `ui dismiss`, `files` `list`,
`filter`, `expand`, `collapse` and `search`, `review` `list`, `add`, `send` and
`clear`, `pr send`, `ci send`, `debug` `tools`, `info`, `samples`, `memory`,
`git`, `mark`, `log`, `report`, `notifications` and `services`, and the hooks'
`agent-hook`, `install-agent-hooks` and `remove-agent-hooks`.

## Differences from Swift, and why

- **`worktrees show` takes `state` only from the tabs.**
- **`worktrees show` names no `unfinishedUpdate` while the app's own merge or
  rebase runs**, as the row does: git's files then read as a stop, and a script
  polling Swift's could take a running rebase for a stopped one.
- **A clear-status answers once the daemon has taken the dots away**, or after a
  second. Swift kept the states in the app, so its listing was right at once.
- **`tabs list` and `tabs show` start no shells.** A tab in a worktree not opened
  since launch has `isLive` false panes, `isDeleted` false and no find bar.
- **A tab moved to a worktree on another host is refused** with `tabNotMoved`:
  its shell runs on the host it started on, and Swift had no hosts.
- **`config global` keeps `fileTabRendering` before anything draws it** (12h), so
  a script's value holds for when rendered tabs land.
- **`info` and `ui dismiss` know three kinds Swift's did not**,
  `quit-confirmation`, `unsafe-paste` and `remote-project`: Swift's quit and
  paste alerts stood outside its list, and it had no hosts. They lack
  `branch-publish` until that question lands.
- **`actions run` counts a tab on a host whose shell is not attached yet as in
  use**, since that shell outlived the app and may be busy. Swift had no hosts.
- **Alerts and questions are listed in the order they come up**, the one on
  screen first. Swift put an alert first, though a question already up hides it.
- **`ui menu` reads the app's own table, not the drawn menus**, so it answers on
  Linux too, where no bar is drawn. Services and the open windows, which macOS
  fills, are never listed, nor is View > Enter Full Screen on macOS. Cut, Copy,
  Paste and Select All always read as enabled.
- **`tabs step` never refuses `fileTabShowsRenderedPage`** until rendered tabs
  land (12h). Into an All changes file not yet read it steps to the file's
  header, as the arrow does, where Swift had read every file.
- **`tabs find` over an All changes tab counts only the files read**, which the
  tab does as they near the view; Swift had read every file. `--close` needs
  the window open, where Swift's did not.
- **`panes find` sends one request**, which the app answers once the scrollback
  has been read, or after two seconds with the count so far. Swift's helper
  polled, its engine counting on a thread of its own.
- **`panes key` presses a US keyboard's keys, with Alt as Alt**, whatever
  `macos-option-as-alt` says. Swift asked macOS what the layout in use types, so
  `alt-b` typed an accent there unless the file made Option Alt.
- **`panes wait --text` reads Rust's regular expressions**, which have no
  look-around and no back-references, where Swift's read `NSRegularExpression`'s.
- **`files search` answers once the whole search ends**, as Swift's did; the
  app's search is not streamed either. A search cleared or replaced first is
  `searchCancelled`, and a host with no git `gitNotFound`.
- **`review send` while an earlier Send is still writing its file is refused**
  with `nothingToSend`, the comments being on their way. Swift wrote the file
  and pasted in one call, so no second Send could come between.
- **`ci send` while an earlier Send is still writing its file is refused** with
  `nothingToHandoff`, as Swift's was once the first had gone. `handoffUnderWay`
  keeps Swift's words, which name the pull request page.
- **Two `pr send --threads` at once do not both send a thread**: the second is
  `handoffUnderWay` while the first writes its file. Swift wrote and pasted in
  one call.
- **`projects add` that fails only refuses** (`projectNotAdded`). Swift also
  showed the "Not a git repository" alert in the window; the helper's caller is
  a script, which reads the refusal.
- **`projects add --host HOST`** and the `host` field of `projects list` are
  new: Swift had no remote hosts. `daemon` is new too; the app runs it on a host
  over ssh (Docs/design/remote-hosts.md), and a user never needs to.
- **`info` lists the main and Settings windows alone.** Swift listed every
  window AppKit had, the About panel too.
- **On Linux a minimized window reads as covered**: X11 and Wayland tell the app
  only that its window is not shown. `tabs step`, `tabs find`, `review add` and
  the `files` requests that act on the list then refuse `windowCovered`, `window
  size` and `full-screen` are taken, and `info` says `isMinimized` false.
- **An unattended macOS run's window counts as on a screen**, though it is never
  shown, so a script can still step a file tab or list files in it.
- **`window size` moves no window on Linux**, where Wayland lets no app place its
  own: one grown past its screen's edge runs off it. On macOS it is slid back on,
  as Swift's was.
- **`window full-screen` answers `noWindow` in an unattended macOS run**, whose
  window is never shown: full screen would put it over the user's work.
- **Each build links its own helper for the hooks.** A release's hook lines run
  `bin/multishell` in the state folder (below) through `$HOME`, as Swift's did;
  a debug build's run `bin.debug-NAME/multishell` beside it, where every Swift
  build re-pointed the one link. The daemon points the link at its helper once
  it serves the socket, on whichever host it runs, where Swift's app did at
  launch. It keeps Swift's `cli/multishell` pointed too, which an installed
  `/usr/local/bin/multishell` may name.
- **`open` sends `bringForward`**, which is new, and starts the app only where
  nobody listens; Swift's always ran `/usr/bin/open`. A helper outside a bundle,
  on Linux or in a target folder, starts the `Multishell` beside it. On Wayland
  an app may not raise itself without a recent press, so the compositor may only
  mark the window as wanting attention.
- **`relay` checks for its shell once a second** while the pipe is quiet, with
  `poll` and `kill(pid, 0)`. Swift woke on the exit itself through kqueue; one
  path for macOS and Linux costs a second's lag, and only after the shell ends.

## The socket's place

`StatePaths` in the daemon: `~/Library/Application Support/Multishell` on macOS,
`$XDG_DATA_HOME/multishell` (else `~/.local/share/multishell`) on Linux. A
release's socket is `multishell.sock`. A debug build's files carry a variant,
from `MULTISHELL_VARIANT` at compile time or else `debug`, so a debug build
never answers on the installed app's socket. `MULTISHELL_CONTROL_SOCKET`
overrides the path in a debug helper only.

## Shutting down

The app's quit handler asks the daemon to shut down: it stops the socket server,
removing the socket file, then closes every session. A quit through
`multishell quit` is answered before the app quits, so the helper sees its reply, then polls until the socket
is gone.

## Driving the app from a script

`MULTISHELL_SCREENSHOT=FILE` saves one shot of the first frame and quits, at the
size `MULTISHELL_WINDOW_SIZE` (`1280x800`, in points) asks for.

`MULTISHELL_UNATTENDED=1` opens the window without taking focus, as a screenshot
run does, for a script that drives it through the helper. Give the app a scratch
`HOME` and `TMPDIR`, and `HISTFILE=` for its shells. Keep that `HOME` short: a
socket path over 104 bytes on macOS (108 on Linux) cannot be served.

`MULTISHELL_SETTINGS_APPEARANCE=dark` or `light` draws the Settings window so
whatever the system's appearance, for a dark shot on a light desktop.
