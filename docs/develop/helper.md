# The helper and its socket

The `multishell` command's lines, replies, refusals and exit codes are what
agent hooks and users' own scripts are written against, so one that changes
breaks them. design/agents/command-line.md says why each request answers as it
does, and `multishell help` lists the commands.

## The binary's name

Cargo builds the helper as `multishell-cli`. macOS's default file system folds
case, so a `multishell` beside the app's `Multishell` in one target folder is
the same file, and whichever links last replaces the other. The shell
integration calls the helper by the path the daemon gives it, and a bundle holds
it as `multishell`, so a user never meets the other name.

## Who answers what

- **The daemon takes a session's reports and never answers them**, so a hook or
  a shell's prompt waits for nothing. The app answers a request, forwarded by
  the daemon to the client that last asked for them.
- **The wire is the JSON scripts already read**: sorted keys, `_0` for an
  unlabelled value, upper-case UUIDs. state-on-disk.md has the encoder.
- **A handler holds a `PendingAnswer`**, which refuses the request where it is
  dropped unanswered, as a window closing before its screenshot drops it. The
  helper would else wait out its 30 seconds.
- **A helper that hangs up withdraws its request.** A `worktrees update` stops
  once its fetch ends, before git writes to the branch, and a `pr send` or
  `ci send` before its paste, so nothing is left half done.

## What a script meets

- **A clear-status answers once the daemon has taken the dots away**, or after a
  second, so a listing straight after it is right.
- **A tab moved to a worktree on another host is refused**, since its shell runs
  on the host it started on.
- **`actions run` counts a tab on a host whose shell is not attached yet as in
  use**, since that shell outlived the app and may be busy.
- **On Linux `tabs find` is refused over a rendered page**, which is in a
  browser. On macOS a find counts nothing until the page has loaded: its `total`
  is then missing from the reply.
- **`ui menu` reads the app's own table, not the drawn menus**, so it answers on
  Linux too, where no bar is drawn. Services and the open windows, which macOS
  fills, are never listed. Cut, Copy, Paste and Select All always read as
  enabled.
- **A second send while the first still writes its file is refused**: the first
  has the comments on their way.
- **`window full-screen` answers `noWindow` in an unattended macOS run**, whose
  window is never shown: full screen would put it over the user's work.
- **`debug scroll` needs a window someone could see**, as only a display asks
  for frames. To time a scroll, start the app without `MULTISHELL_UNATTENDED`
  and put more in the view than the scroll covers: past its end the same frame
  is drawn again and counted.
- **On Wayland `open` may only mark the window as wanting attention**: an app
  may not raise itself there without a recent press.
- **`relay` checks for its shell less and less often, up to every 32 s.** At one
  check a second, an idle shell's relay would wake each second for life. Cost:
  where a child of the shell holds the pipe open, the relay can outlive the
  shell by 32 s.
- **`worktrees show` names no `unfinishedUpdate` while the app's own merge or
  rebase runs**: git's files then read as a stop, and a polling script could
  take a running rebase for a stopped one.
- **On Linux a minimized window reads as covered**: X11 and Wayland tell the app
  only that its window is not shown, so `info` says `isMinimized` false.
- **An unattended macOS run's window counts as on a screen**, though it is never
  shown, so a script can still step a file tab or list files in it.
- **`window size` moves no window on Linux**, where Wayland lets no app place
  its own: one grown past its screen's edge runs off it.
- **`tabs step` and `tabs find` over All changes reach only the files read so
  far**, which the tab reads as they near the view.
- **`panes find` can print a count still growing**, after two seconds of a long
  scrollback.
- **`panes key` presses a US keyboard's keys, with Alt as Alt**, whatever
  `macos-option-as-alt` says, so `alt-b` never types an accent.
- **`panes wait --text` reads Rust's regular expressions**, which have no
  look-around and no back-references.

## The socket's place

state-on-disk.md says where each build's socket is, and daemon/remote-hosts.md
where a host's is. `MULTISHELL_CONTROL_SOCKET` overrides the path in a debug
helper only.

`multishell quit` is answered before the app quits, so the helper sees its
reply, then polls until the socket is gone.

## Driving the app from a script

`MULTISHELL_SCREENSHOT=FILE` saves one shot of the first frame and quits, at the
size `MULTISHELL_WINDOW_SIZE` (`1280x800`, in points) asks for. A launch selects
no worktree, so a shot of one takes `worktrees select` and `debug screenshot`.

`MULTISHELL_UNATTENDED=1` opens the window without taking focus, as a screenshot
run does, for a script that drives it through the helper, and draws the Files
panel's tick boxes as the front window's. Give the app a scratch `HOME` and
`TMPDIR`, and `HISTFILE=` for its shells.

`MULTISHELL_SETTINGS_APPEARANCE=dark` or `light` draws the Settings window so
whatever the system's appearance, for a dark shot on a light desktop.

`scripts/screenshots/` holds what takes the pictures, each on a Mac only but for
`window.sh`, which runs on Linux too through `scripts/linux-run.sh`:

- `readme.sh <out-dir> [<Multishell.app>]` takes README.md's. It needs `magick`
  and `oxipng`.
- `capture.sh <app-binary> <helper-binary> <out-dir>` shoots every view the
  helper reaches in each built-in theme, from what `fixture.sh` made.
- `theme-audit.sh [<out-dir>]`, run by `make theme-audit`, looks for colours the
  theme does not reach (design/appearance/themes.md).
- `window.sh <out-dir>` takes a git log, and a shell's own title and state.
