# One app on two systems

How the code keeps macOS and Linux apart, and how to check Linux from a Mac.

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
- **What stands in on Linux where macOS alone has the call**: `/proc` for sysctl
  and libproc, `/proc/pressure/memory` for the system's memory pressure,
  `MSG_NOSIGNAL` on each send for `SO_NOSIGPIPE`, and X11's `GetImage` for
  GPUI's `render_to_image`.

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
- **Dates on Linux are in the app's English**, with the locale's 12 or 24 hours.
  A locale data crate would write them and the numbers with no `unsafe`, for a
  few MB; worth it once the app is translated.

## Paths

- **A path id is composed (NFC) on macOS**: git prints composed paths, a saved
  file may hold a decomposed one, and APFS treats both as one name. A review
  file is named by a hash of the decomposed spelling, so those already on disk
  are found. Linux leaves path bytes alone.
- **A changed file is told in both spellings on macOS** where they differ: the
  watcher hears the one on disk, and a tab may hold that one, from a listing of
  the disk, or git's.

## Checking Linux from a Mac

- **`cargo check --target aarch64-unknown-linux-gnu -p <crate>`** type-checks
  the Linux branches with no container, after
  `rustup target add aarch64-unknown-linux-gnu`.
- **`scripts/linux-run.sh cargo test -p <crate>`** runs them in a Debian
  container, through Apple's `container`, with zsh, bash, fish, tcsh, ksh, dash
  and git. Set `MULTISHELL_TARGET_SUFFIX` to keep a second container's build
  apart.
