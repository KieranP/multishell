# The files hooks are written in

The line every hook runs, and what Add, Update and Remove do to a file of the
user's.

## The hook line

- **The hook line runs the helper rather than `exec`ing it, and exits zero
  whatever became of it.** Two agents block a tool call on a non-zero hook exit,
  so with `exec` a helper killed by Gatekeeper would stop the agent working.
  Cost: one short-lived shell per event.
- **The line sets no variable, so it parses in fish as well as sh**: which shell
  an agent runs its hooks through is not ours to choose.
- **Gemini counts its timeout in milliseconds**, where the obvious number would
  kill the helper before it reached the socket.
- **Codex clamps its two exit events' hooks to three seconds** and warns at
  every start where one asks for more, so those two are written as three.

## Whose file it is

- **Claude's hooks go in `$CLAUDE_CONFIG_DIR/settings.json` where that is set**,
  the directory Claude reads in place of `~/.claude`, and Gemini's in
  `$GEMINI_CLI_HOME/.gemini/settings.json`, the home Gemini reads its settings
  under. The app reads both from the login shell's environment, as a terminal
  there has it, and names that file in Settings; the command-line tool from its
  own.
- **Copilot reads a directory of hook files rather than a settings file**, so
  its file is ours alone: written whole, deleted to remove, no copy kept. If the
  user has a file of their own at that name, Add copies it aside first.
- **No file is rewritten unasked, ours or the user's.** The row offers Update
  instead. A write sorts the keys of a user's file and re-indents it, and a file
  of ours may hold a hand edit nothing in it shows. Cost: a fix in the hooks
  reaches only those who press Update.
- **A settings file holding any hook of ours counts as installed.** One missing
  an event reads as needing Update, not as not installed.
- **A `claude-hook` line is known as ours**, though Add writes `agent-hook`. A
  settings file may still hold one, and the helper exits 0 on it: an unknown
  command exits 2, which Claude takes as blocking a tool, a prompt or a stop.
  Update replaces it.
- **Codex runs no hook it has not been told to trust**, so its row says to run
  `/hooks` in Codex once. The app cannot trust a hook for the user.

## Writing a user's file

- **A settings file that is a symlink is written through, not over.** An atomic
  write would leave a regular file where a dotfiles repo's link was.
- **A settings file that names a key twice is refused**, as JSONC is: a parser
  keeps one of the two, and a rewrite could keep the copy the agent ignores.
  Keys are compared once their escapes are decoded, as both parsers compare
  them.
- **The first write keeps a copy, and it sits beside the link**, not in the repo
  the link points into, where it would show up in the user's next `git status`.
- **An event holding anything but a list is never written over.** A string, an
  object or a shape a later version takes is the user's and could not be put
  back, so Add refuses and names the event.
- **Remove takes out our hooks and nothing else.** A group can hold a hook of
  the user's beside ours, such as an audit hook added to our entry, so ours are
  taken out of the group and the group stays.
- **Numbers are written back as the user spelled them**: read as doubles, a
  short decimal comes back long and a round one loses its `.0`.
- **A file that is not valid UTF-8 is refused**: reading it loosely would write
  a replacement character over a byte of the user's. A byte order mark at the
  start is skipped and not written back; the copy keeps it.
- **A settings file with comments is refused**, as rewriting it would take them
  out. Gemini's settings allow comments. Cost: those users add the entries by
  hand, so the alert names the file and points at the JSON. The row's status
  does read past comments, or entries added by hand would read as not installed.
