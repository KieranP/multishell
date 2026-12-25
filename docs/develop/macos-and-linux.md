# One app on two systems

How the code keeps macOS and Linux apart, what stands in for a call only one of
them has, and how to check Linux from a Mac.

## Where a branch goes

- **An OS branch (`target_os`) picks, it does not ask.** What the desktop is
  asked for, and what the debug tools ask of the app's own processes, is in
  `multishell-platform`. What the system is asked about any other process, a
  disk or a file is in the daemon, `multishell-subprocess` or `multishell-git`.
  Elsewhere a branch picks a key, a word, a size, a default, or which module or
  call a system gets, such as a page in the window or in the browser.
- **Two long implementations keep one API**, in `macos.rs` and `linux.rs` under
  their module. Two short ones stand side by side.
- **A Linux reading that has no equal answers `None`**, as the GPU ledger does,
  rather than a guess.

## What stands in for what

| macOS                         | Linux                                      |
| ----------------------------- | ------------------------------------------ |
| sysctl and libproc            | `/proc`                                    |
| The system's memory pressure  | PSI, `/proc/pressure/memory`               |
| `SO_NOSIGPIPE` on a socket    | `MSG_NOSIGNAL` on each send                |
| `~/Library`                   | The XDG directories (state-on-disk.md)     |
| GPUI's `render_to_image`      | X11's `GetImage`, as GPUI has no such call |
| A rendered page in the window | A page in the default browser              |
| A shortcut with ⌘             | One with Ctrl and Shift or Alt             |

design/files/rendered-tabs.md and design/shortcuts.md give the reasons for the
last two.

## Numbers and times

- **`locale_conventions.rs` holds what macOS 27.3 says each locale writes**,
  since Rust has no safe call for it on Linux: the thousands separator, the
  decimal mark, and whether the clock counts twelve hours. It lists what differs
  from a comma and a point, by language and then by region.
- **Take a row from the system, never from memory.** `NSLocale` gives the
  separators and a short `NSDateFormatter` the hours, for each of `NSLocale`'s
  `availableLocaleIdentifiers`. No test asks macOS, as an update of it changes
  the answers.
- **On Linux numbers follow `LC_NUMERIC` and the clock `LC_TIME`**, under
  `LC_ALL` and over `LANG`, as other programs there do. The app's words follow
  `LANGUAGE` and `LC_MESSAGES`.

## Paths

- **A path id is composed (NFC) on macOS**: git prints composed paths, a saved
  file may hold a decomposed one, and APFS treats both as one name. A review
  file is named by a hash of the decomposed spelling, so those already on disk
  are found. Linux leaves path bytes alone.

## Checking Linux from a Mac

- **`cargo check --target aarch64-unknown-linux-gnu -p <crate>`** type-checks
  the Linux branches with no container, after
  `rustup target add aarch64-unknown-linux-gnu`.
- **`scripts/linux-run.sh cargo test -p <crate>`** runs them in a Debian
  container, through Apple's `container`, with zsh, bash, fish, tcsh, ksh, dash
  and git. Set `MULTISHELL_TARGET_SUFFIX` to keep a second container's build
  apart.
