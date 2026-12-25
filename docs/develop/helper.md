# The helper and its socket

The `multishell` command's lines, replies, refusals and exit codes are what
agent hooks and users' own scripts are written against, so one that changes
breaks them.

## Where things are

- `crates/multishell-cli`: the binary. Argument parsing, help, refusal wording
  and the reports the shell integration and hooks send.
- `crates/multishell-daemon/src/helper_socket/`: the socket client and server,
  newline-framed JSON lines of at most 64 KB, and the socket's lock file.
- `crates/multishell-daemon/src/control/`: the wire types, `ControlRequest`,
  `ControlReply`, `ControlRefusal` and `SessionStateReport`, in the JSON scripts
  already read: sorted keys, `_0` for an unlabelled value, upper-case UUIDs.
- `crates/multishell/src/window_requests.rs`: passes each request the app
  answers to its command group's file under `window_requests/`.

The helper links the daemon crate for these types, never GPUI.
build/helper-builds.md has its size.

## The binary's name

Cargo builds the helper as `multishell-cli`. macOS's default file system folds
case, so a `multishell` beside the app's `Multishell` in one target folder is
the same file, and whichever links last replaces the other. The shell
integration calls the helper by the path the daemon gives it, and a bundle holds
it as `multishell`, so a user never meets the other name.

## Who answers what

- **The daemon** reads each line. A session report (`state`, `command-started`,
  `command-finished`, or a line `relay` reads from a bash shell) goes to the
  session whose pane id it names and changes its state; a report for no session
  changes nothing. Reports get no answer.
- **The app** answers a request: the daemon forwards it over the protocol to the
  client that last asked for window requests, and writes the reply back to the
  helper. With no app connected the helper gets `noWindow`. A handler holds a
  `PendingAnswer`, which refuses the request where it is dropped unanswered, as
  a window closing before its screenshot drops it. A helper that hangs up first
  is told to the app as withdrawn, which stops a `worktrees add`: the hook or
  `git worktree add` running then, or the next one where none is. A
  `worktrees update` stops once its fetch ends, before git writes to the branch,
  and a `pr send` or `ci send` wherever it is before its paste. A `debug scroll`
  stops at the wheel's next turn.

`multishell help` lists the commands, and `ControlRequest` in
`control/request.rs` the requests the app answers.

## What a script can rely on

- **`tabs list` and `tabs show` start no shells.** A tab in a worktree not
  opened since launch has `isLive` false panes, `isDeleted` false and no find
  bar.
- **A clear-status answers once the daemon has taken the dots away**, or after a
  second, so a listing straight after it is right.
- **A tab moved to a worktree on another host is refused** with `tabNotMoved`:
  its shell runs on the host it started on.
- **`actions run` counts a tab on a host whose shell is not attached yet as in
  use**, since that shell outlived the app and may be busy.
- **`tabs step` is refused over a page with `fileTabShowsRenderedPage`**, and on
  Linux `tabs find` too, its page being in a browser. Closing a find left from
  the rows still works there. On macOS a find counts nothing until the page has
  loaded: its `total` is then missing from the reply.
- **Alerts and questions are listed in the order they come up**, the one on
  screen first.
- **`ui menu` reads the app's own table, not the drawn menus**, so it answers on
  Linux too, where no bar is drawn. Services and the open windows, which macOS
  fills, are never listed, nor is View > Enter Full Screen on macOS. Cut, Copy,
  Paste and Select All always read as enabled.
- **`files search` answers once the whole search ends.** A search cleared or
  replaced first is `searchCancelled`, and a host with no git `gitNotFound`.
- **A second send while the first still writes its file is refused**:
  `review send` with `nothingToSend`, `ci send` with `nothingToHandoff`, and
  `pr send --threads` with `handoffUnderWay`. The first has the comments on
  their way.
- **`window full-screen` answers `noWindow` in an unattended macOS run**, whose
  window is never shown: full screen would put it over the user's work.
- **`debug scroll` needs a window someone could see**, as only a display asks
  for frames. An unattended macOS run refuses it with `noWindow`, so start the
  app without `MULTISHELL_UNATTENDED` to time a scroll. A window covered at
  either end of the scroll, or asked for no frame, is `windowCovered`. Put more
  in the view than the scroll covers, 9,000 points unless told: past its end the
  same frame is drawn again and counted.
- **`open` starts the app only where nobody listens.** A helper outside a
  bundle, on Linux or in a target folder, starts the `Multishell` beside it. On
  Wayland an app may not raise itself without a recent press, so the compositor
  may only mark the window as wanting attention.
- **`relay` checks for its shell a second after the pipe goes quiet, then twice
  as long after each time, up to 32 s**, with `poll` and `kill(pid, 0)`, on both
  systems. At one check a second, an idle shell's relay would wake each second
  for life. Cost: where a child of the shell holds the pipe open, the relay can
  outlive the shell by 32 s.

## What a script may trip over

- **`worktrees show` takes `state` only from the tabs**, and names no
  `unfinishedUpdate` while the app's own merge or rebase runs: git's files then
  read as a stop, and a polling script could take a running rebase for a stopped
  one.
- **`info` and `ui dismiss` know `quit-confirmation`, `unsafe-paste` and
  `remote-project`** beside the sheets and questions.
- **`info` lists the main and Settings windows alone**, not the About panel.
- **On Linux a minimized window reads as covered**: X11 and Wayland tell the app
  only that its window is not shown. `tabs step`, `tabs find`, `review add` and
  the `files` requests that act on the list then refuse `windowCovered`,
  `window size` and `full-screen` are taken, and `info` says `isMinimized`
  false.
- **An unattended macOS run's window counts as on a screen**, though it is never
  shown, so a script can still step a file tab or list files in it.
- **`window size` moves no window on Linux**, where Wayland lets no app place
  its own: one grown past its screen's edge runs off it. On macOS it is slid
  back on.
- **`tabs step` into an All changes file not yet read stops at the file's
  header**, and `tabs find` over that tab counts only the files read, which the
  tab does as they near the view. `tabs find --close` needs the window open.
- **`panes find` can print a count still growing**, after two seconds of a long
  scrollback.
- **`panes key` presses a US keyboard's keys, with Alt as Alt**, whatever
  `macos-option-as-alt` says, so `alt-b` never types an accent.
- **`panes wait --text` reads Rust's regular expressions**, which have no
  look-around and no back-references.
- **`projects add` says a remote host's trouble** in the refusal, as it says
  every reason a project was not added.
- **`daemon` is for the app**, which runs it on a host over ssh
  (design/remote-hosts.md). A user never needs to.
- **Each build links its own helper for the hooks** (state-on-disk.md), so hooks
  installed by a debug build report to that build alone.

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
`multishell quit` is answered before the app quits, so the helper sees its
reply, then polls until the socket is gone.

## Driving the app from a script

`MULTISHELL_SCREENSHOT=FILE` saves one shot of the first frame and quits, at the
size `MULTISHELL_WINDOW_SIZE` (`1280x800`, in points) asks for. A launch selects
no worktree, so a shot of one takes `worktrees select` and `debug screenshot`.

`MULTISHELL_UNATTENDED=1` opens the window without taking focus, as a screenshot
run does, for a script that drives it through the helper, and draws the Files
panel's tick boxes as the front window's. Give the app a scratch `HOME` and
`TMPDIR`, and `HISTFILE=` for its shells. Keep that `HOME` short: a socket path
over 104 bytes on macOS (108 on Linux) cannot be served.

`MULTISHELL_SETTINGS_APPEARANCE=dark` or `light` draws the Settings window so
whatever the system's appearance, for a dark shot on a light desktop.

`scripts/screenshots/readme.sh <out-dir> [<Multishell.app>]` takes README.md's
pictures, on a Mac only, and needs `magick` and `oxipng`.

`scripts/screenshots/capture.sh <app-binary> <helper-binary> <out-dir>` shoots
every view the helper reaches in each built-in theme, on a Mac, from what
`scripts/screenshots/fixture.sh` made. `scripts/screenshots/window.sh <out-dir>`
takes two, a git log and a shell's own title and state, on Linux too through
`scripts/linux-run.sh`.
