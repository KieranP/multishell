# Builds for remote hosts

The app copies a build of `multishell` to each remote host
(daemon/remote-hosts.md), so it carries one per system:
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
  the licence tool. musl's text is in `licenses/`.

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
- **musl's own allocator stays.** On an idle machine, three rounds of eight
  terminals printing 32 MB each took 2.9 s with it and 2.8 s with glibc's, and
  1.5 s of processor time against 1.4. Listing 20,000 files forty times, four at
  once, took 0.92 s against 0.81 and 0.49 s of processor time against 0.15,
  which is 3 ms a listing. The daemon then held 6 MB against 30 to 36, and a
  faster allocator would be another crate.
- **Optimising for size is not used.** It would also build libghostty-vt as
  `ReleaseSmall`, and the host's daemon parses every byte its terminals print.

## Checking one

- **The copy over a real sshd**, in the Linux container with a key made there:
  `scripts/linux-run.sh scripts/linux/ssh-install-check.sh`, after
  `make helpers` in it. It connects to a host with no helper, with another
  build's and with this one, then asks for a system no build is for.
- **The app against a host**, from a Mac: `scripts/linux-ssh-host.sh start DIR`
  runs the Linux image as an ssh host on 127.0.0.1, with a repository at
  `/home/dev/code/widgets`. It writes a scratch key, an ssh config naming the
  host `linux-box`, and `DIR/bin/ssh`, which uses only those: put `DIR/bin`
  first on the app's PATH. Nothing under `~/.ssh` is read or written. `stop`
  ends it, and `MULTISHELL_SSH_PORT` moves it off port 2222.
- **What builds cost as a host's daemon**: the ignored test
  `what_each_build_costs_as_a_hosts_daemon`, given them as
  `MULTISHELL_BUILDS_TO_COMPARE=musl=PATH,glibc=PATH`. It prints the time, the
  daemon's processor time and its memory for terminals printing and for file
  listings. Compare builds of one profile, as a debug one optimizes only
  Ghostty.
