# Builds for remote hosts

The app copies a build of `multishell` to each remote host (rust-daemon.md), so
it carries one per system: `multishell-linux-x86_64` and
`multishell-linux-aarch64`. A Linux app reaches a Mac host only with
`multishell-macos-aarch64`, made on a Mac, put beside it by hand.

- **`make helpers` builds them all** into `target/bundle/helpers/`: the two
  Linux ones on either system, and the Mac one on a Mac, whose SDK it needs. It
  stops at a Rust target that is not installed and prints the
  `rustup target add` line for it.
- **`make release` takes the Linux ones whose target is installed** and ends
  with a note naming the rest. It never fails for want of one. `make app` takes
  none, as each is minutes of building; put one beside `target/debug/Multishell`
  by hand to try a host from `make run`.
- **They go in `Contents/Resources` on a Mac and beside the app on Linux.** In
  `Contents/MacOS` codesign would take a Linux binary for code it has to sign.
- **A Mac bundle has none for a Mac host**, which is given the app's own helper.
  On Linux the named build is used even for a host like this machine, as the
  app's helper needs a glibc at least as new as the one it was built with.
- **The Linux ones are static, on musl**, so one runs on any distribution and
  release. Rust's own linker makes them: a Mac's makes no Linux binary, and `cc`
  on Linux only its own architecture's. Zig builds libghostty-vt for either, and
  it needs nothing but libc.
- **`crates.txt` covers them too**: make-app.sh names each one's Rust target to
  the licence tool. musl's text is in `Licenses/`.

## Size and the copy

A host is given each app version once, over the user's ssh, before its first
terminal there opens. The `helper` profile in `Cargo.toml` is for that. The
helper for Apple silicon, the only one measured so far:

| Profile                      | Size    | Compressed by ssh |
| ---------------------------- | ------- | ----------------- |
| release                      | 12.7 MB | 4.3 MB            |
| stripped                     | 9.7 MB  | 3.8 MB            |
| stripped, thin LTO           | 8.5 MB  | 3.5 MB            |
| stripped, fat LTO (`helper`) | 8.1 MB  | 3.5 MB            |

- **The copy alone turns ssh's compression on.** At 10 Mbit/s that is about 3
  seconds in place of 6 and a half, or 10 for an unstripped release. It costs a
  quarter second of one core. The daemon's connection goes without: a key and
  its echo are too small to gain.
- **Optimising for size is not used.** It would also build libghostty-vt as
  `ReleaseSmall`, and the host's daemon parses every byte its terminals print.
