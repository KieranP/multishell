# Shells an earlier build runs on a host

An updated app starts its own build's daemon on a host (remote-hosts.md), while
the shells its tabs left running belong to the daemon of the build before. The
new daemon finds them and stands between the app and the old one. The app is
told nothing of it.

- **Why a relay and not a handover**: a pty and its screen would have to pass
  from one daemon to the other, with the old one's code already on the host and
  its terminal state in libghostty's memory. Two daemons run for as long as an
  old shell does, which costs the old one's memory.
- **Asked only when needed**: as a pane opens that no session here runs, as one
  closes, and as the app names a session this daemon does not know, which a pane
  reattaching over a new connection does. The builds asked are the folders
  beside this one's own whose `daemon.sock` answers.
- **Per app connection**: each has its own links, so the old daemon tells one
  app from another and hears each leave. A link hangs up as the last session
  routed over it is closed, or the old daemon would never be idle.
- **Frames pass as they are**, the app's request ids included. The daemon's own
  requests over a link count from 2^63, past any the app will reach.
- **A daemon asks nothing on behalf of a daemon** (`is_from_a_daemon` in the
  hello). Two of them otherwise pass a pane's close back and forth without end.
- **An old daemon that answers nothing** is given 2 s and then left alone until
  the app connects again. A close it may have missed is refused with
  `OtherBuildSilent`, so the app still owes it.
- **An old daemon that dies** ends each session routed to it, with no exit
  status, and what the app had asked of them is answered `NoSuchSession`.
- **The forwarded ssh agent**: a relay points the link of every build with a
  running daemon at its connection's agent, not its own build's alone.

## The session protocol

Two builds rarely share a protocol version, which any message raises. What they
say of a session is versioned apart, as `SESSION_PROTOCOL_VERSION`, and a hello
carries both. A daemon takes a connection that matches on either; the app still
asks for the whole protocol.

`session_messages_v1.txt` pins every message of it, and a test fails where one
is written otherwise.

- **A new field with a serde default** is read by both builds: pin the new text
  under the same version.
- **Anything else** raises the version, which leaves the shells of builds before
  it behind.
- **A snapshot of another format** raises it too. Moving libghostty can bring
  one, and no test sees it.

## What it does not cover

- **A build with another session protocol**, or from before there was one: its
  shells run on unseen, their tabs start new ones, and a close is answered as
  done. Keeping it owed would have the app ask for ever.
- **`multishell` commands that need the window**, run in an old shell, find no
  app: the old daemon's window requests are not passed on. Agents' states are.
- **A report that names a directory and no pane** reaches the build its helper
  belongs to, and the debug window's memory table counts this daemon alone.
