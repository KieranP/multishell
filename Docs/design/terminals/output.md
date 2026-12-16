# From a program to the screen

How a terminal's output gets from its pty to the daemon's copy of the screen and
to the window's, and what holds it up on the way. The diagram is in
develop/rust-data-flow.md.

- **Each session's pty is read on a thread of its own**, as Ghostty reads it.
  macOS holds 1 KB of a pty's output and stops the program there, and one read
  returns no more than that. Reading between parses stopped the program for each
  parse: a test program wrote 177 MB/s to a reader that never left and 78 MB/s
  to one away for 10 us a read.
- **A thread each, and not one for all.** One thread would have to stop watching
  a pane whose session is behind and take it up again later, and share its reads
  out between two floods. A thread for each pane just waits. It costs three
  more descriptors and a small stack, and sleeps in the kernel while its program
  is quiet.
- **Less than 1 KB goes to the session at once.** It is an echo or a redraw. A
  full 1 KB means the program is waiting to write more, so the thread reads
  again at once, up to 16 times. It sleeps for more only while the session has
  another batch to parse first: 1 ms at a time, 3 ms in all. The numbers are
  Ghostty's.
- **A batch is at most 64 KB, and every queue is counted in batches.** Two wait
  for the session, eight for the connection and eight for the pane, with 256 KB
  in the pipe between. That is under 2 MB in all, about what still prints after
  a Ctrl-C. With every queue full the thread stops reading and the kernel
  stops the program.
- **A connection delivers in order**, so a pane no one reads holds up every reply
  behind its output. The app starts reading a pane as soon as it is attached,
  and closing one lets go of what it had not read.
- **A pane takes at most one queue's worth in a turn of the main thread**, or a
  flood that refills the queue as it empties would never let a frame out.
- **The session watches its pty for room to write and not for output.** Watched
  for both, the sessions' thread woke for every 1 KB that the other thread read.
- **The thread ends with the session**, whichever way that ends: the pty closes,
  the session lets go of the output, or the daemon stops. Nothing waits for it.
  Letting go writes a byte to a pipe the thread also sleeps on. The pipe's
  closing would not do, as a program started while the pipe was being made can
  hold a copy of it.
- **A program's exit is awaited in a task of its own.** Awaited in the session's
  loop, every turn of it asked the kernel again. The exit still comes after the
  last output: the session reads on until the pty closes or is quiet for 250 ms,
  as a job left in the background may hold it open.
- **Every byte is parsed twice**, once in the daemon and once in the window. It
  is the price of terminals that outlive the window and of a dot that is right
  with no app connected. Swift parsed once.
