# Builds for remote hosts

The app copies a build of `multishell` to each remote host
(rust-daemon/remote-hosts.md), so it carries one per system:
`multishell-linux-x86_64` and `multishell-linux-aarch64`. A Linux app reaches a
Mac host only with `multishell-macos-aarch64`, made on a Mac, put beside it by
hand.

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
terminal there opens. The `helper` profile in `Cargo.toml` is for that. It makes
the aarch64 Linux build 9.1 MB, 4.1 MB compressed, and the x86_64 one 10.8 MB
and 4.5 MB. The Apple silicon one, under each profile tried:

| Profile                      | Size    | Compressed by ssh |
| ---------------------------- | ------- | ----------------- |
| release                      | 12.7 MB | 4.3 MB            |
| stripped                     | 9.7 MB  | 3.8 MB            |
| stripped, thin LTO           | 8.5 MB  | 3.5 MB            |
| stripped, fat LTO (`helper`) | 8.1 MB  | 3.5 MB            |

- **The copy alone turns ssh's compression on.** At 10 Mbit/s the aarch64 Linux
  build then takes about 3 seconds in place of 7. It costs a quarter second of
  one core. The daemon's connection goes without: a key and its echo are too
  small to gain.
- **Whether to replace musl's own allocator is open.** Over three rounds on a
  busy machine, eight terminals printing took the daemon 2.8, 4.5 and 3.3 s of
  processor time, against glibc's 2.5, 3.0 and 3.2 s. Listing 20,000 files took
  0.7 to 0.8 s against 0.6 s. The daemon held 6 MB where glibc's held 26 to 29.
  Another allocator would spend some of that memory, so measure on an idle
  machine first.
- **Optimising for size is not used.** It would also build libghostty-vt as
  `ReleaseSmall`, and the host's daemon parses every byte its terminals print.

## Checking one

- **The copy over a real sshd**, in the Linux container with a key made there:
  `Scripts/linux-run.sh Scripts/linux/ssh-install-check.sh`, after
  `make helpers` in it. It connects to a host with no helper, with another
  build's and with this one, then asks for a system no build is for.
- **What builds cost as a host's daemon**: the ignored test
  `what_each_build_costs_as_a_hosts_daemon`, given them as
  `MULTISHELL_BUILDS_TO_COMPARE=musl=PATH,glibc=PATH`. It prints the time, the
  daemon's processor time and its memory for terminals printing and for file
  listings. Compare builds of one profile: a debug one takes half a minute to
  parse a megabyte.
