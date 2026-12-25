# What remains

CHECKS.md says what needs the owner. An open box below is work still to do. It
is finished when it runs on macOS and Linux and passes lint and tests.

<details open>
<summary><b>Open issues</b></summary>

- [ ] Mend what the owner's checks of the final build find (CHECKS.md).
- [ ] Take the whole benchmark again into BENCHMARK.md, against the newer of the
      two earlier builds it names. The `whole` rows are from before the third
      window buffer and panes under `login`, and the `trial` rows from one
      launch each. It takes the Mac to itself for about 45 minutes: no launch is
      measured while another app keeps the front.

</details>

<details open>
<summary><b>Bugs from the Swift to Rust port</b></summary>

Found by reading `bffed229a` against Swift's `7dd32d148`. The hunt stopped early
on 2026-12-25: the daemon and pull requests and CI are covered. Terminals and
shell integration, agents, git and worktrees, files and search, saved state,
settings and the command line, and the window are not.

No open bug is left of those found.

</details>

<details open>
<summary><b>Left as they are, with a reason</b></summary>

**Terminals**

- On a Mac, an input method never sees a key held with Control unless it is
  composing, so the Japanese one's Ctrl+Shift+J reaches the program and the mode
  stays. GPUI skips the input method for Control. Handing it the key needs an
  unsafe macOS call that nobody here has the input method to try (owner's call).
- Keys typed while a host is away go nowhere, as remote-hosts.md binds.
- With 12 copies of `multishell-daemon`'s `tests/sessions.rs` at once the paste
  past the frame limit fails, as macOS then slows each write to a pty 170 times.

**Window, menus and settings**

- The Send menu ticks the chosen agent and Settings' Notifications bell has no
  slanted line across it. The owner keeps both (2026-12-24).
- Promised files, as from Photos and Mail, are not taken on a drop. That would
  mean replacing methods of GPUI's own window class
  (docs/design/terminals/paste-and-drop.md). Asked for upstream on 2026-12-17:
  <https://github.com/zed-industries/gpui/discussions/727>.
- A minimized window reads as covered on Linux; GNOME takes Ctrl+Alt+arrows.
- Settings on Linux follows the desktop's light or dark only where GPUI can read
  it; otherwise it draws light.
- Linux writes dates in the app's English with the locale's 12 or 24 hours, and
  numbers by a table of separators. A locale data crate would do it with no
  `unsafe`, for a few MB; worth it once the app is translated.

**Files and search**

- Git config and ignore files draw as plain text, as no grammar crate for them
  takes our tree-sitter.
- Search sorts files in git's byte order; Linux greps in `C.UTF-8`; the page
  searches again when git counts move, not on every watched path.

**Worktrees**

- A worktree at a folder whose path is not UTF-8 is left out of the sidebar, as
  hook and session environments and branch names are text.
- On Linux a copied directory is walked and copied file by file, not cloned
  whole.
- The app holds about eight folders open for each worktree on a Mac: `notify`
  has FSEvents watch each root's whole path and has no setting for it. They cost
  no reads, and launch raises the open-file limit to 10,240.

**Hosts and the daemon**

- The host socket path must fit `sun_path`, so a home over about 55 bytes cannot
  serve; two apps of one build on one host share its daemon.
- On macOS a refused connect reads as no daemon, so a wedged old build's daemon
  does not keep its folder from removal after 30 unused days.
- A remote build copied before the `last-used` marker counts its copy time as
  its last use.

**Debug tools**

- `debug log --follow` can miss the first lines of an app that quits and starts
  again within the second between two looks.

**Code, building and CI**

- `theme` and `metrics` stay two values, though most views read both
  (multishell-17). A pair would save one line a view, and `Look` already names a
  dozen views' own colours and sizes.
- CI builds no Linux helpers for remote hosts yet, as no test needs the musl
  targets. The owner wants CI to build the binaries in time.
- A cold build needs the network, as grammars build from archives pinned by hash
  rather than kept in this repository.

</details>
