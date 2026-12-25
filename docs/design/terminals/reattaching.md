# Coming back to a running session

What a pane shows when it attaches to a session that is already running: after a
dropped connection, or after the app starts again with a shell still up on
another host. The code for both ends is `terminal_snapshot.rs` in the daemon's
crate.

- **The daemon sends libghostty's own binary snapshot**, for every pane. Sent as
  text, a pane would hold only the screen in use: one that came back under `vim`
  would lose the shell's screen and its scrollback once `vim` quit. The snapshot
  has both screens, the modes, and a sequence the program had half written.
- **This app's colours and limits win over the host's.** The snapshot has the
  defaults of the terminal it was taken of, and the app sets its own again. A
  colour the program chose stays.
- **The newest images come back with their pixels**, up to 40 MB of them here
  and 8 MB over ssh, before compression. One 4K picture is 33 MB, and no other
  pane of a host is answered while a snapshot crosses: 8 MB that will not
  compress takes 6 seconds at 10 Mbit/s. An older image keeps its place and is
  drawn once the program sends it again.
- **The format does not depend on the machine.** libghostty writes every number
  little-endian and turns its cells into a fixed layout where the machine's
  differs, so an x86 Linux host and an arm64 Mac read each other's. Its version
  is checked, and Multishell runs its own build on both ends.
- **It is compressed for another host only**, as any long frame is
  (develop/daemon/overview.md). 10,000 lines of coloured source, 200 columns
  wide, are 2.2 MB, and 0.28 MB after 7 ms of compressing. On this machine those
  7 ms would save about 1 ms of copying. The same lines sent as text are 0.89
  MB, and take 3.4 ms to make and 3.1 ms to read, against 1.1 and 3.5 for the
  snapshot.
- **All of the user's `scrollback-limit` comes back**, or
  `scrollback-limit-lines` (owner's call, 2026-12-17). The app sends both to the
  daemon with each session and again as the file changes, the daemon reading no
  settings. With two apps on one session, the last to send decides, and a lower
  limit drops the older lines at once.
- **The daemon keeps 200 MB a session at most**, even for `unlimited`: past that
  a snapshot could pass the app's own limits below and be refused whole. 200 MB
  is about 115,000 lines of 200 columns. The app keeps more while it runs.
- **The daemon compresses a session's history a second after output**, in short
  steps on the sessions' thread. 10,000 lines of 200 columns took 17.6 MB and
  then 1.3 MB; the default limit's 50 MB, 28,800 lines, took 1.7 MB. The test
  lines were much alike, so real ones save less. More output does not put a step
  off, as an agent's spinner never stops. `scrollback-compression = false` in
  the user's file stops it, told to the daemon as the limits are.
- **The connection drops the older pixels and compresses it, not the sessions'
  thread**, where every other session would wait. The frames behind it on that
  connection wait for it.
- **A host is not trusted with it.** Each record has a checksum, so one cut or
  altered is refused. A host can forge those, and libghostty takes two things on
  a page's word: the memory it needs, up to 4 GB for a few bytes, and its width,
  which makes a resize write outside the page where it is not the terminal's.
  The app checks both first, and refuses more than 1 GB for all pages. Bytes
  that expand past 256 MiB end the connection.
- **A pane whose snapshot is refused says so in a line**, draws what comes
  after, and asks the program to draw again by making the terminal a row shorter
  and back. A shell that is quiet would otherwise leave it empty.
- **The snapshot starts the screen over.** Attaching twice on one connection can
  bring output for the first attach ahead of the second's snapshot, which has
  that output in it too.
