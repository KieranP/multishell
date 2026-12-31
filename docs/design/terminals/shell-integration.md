# Shell integration

What a shell reports, through the integration injected into zsh, bash and fish.
bash needs the most and has [its own file](bash-integration.md).

## Every shell

- **Shell integration is injected, never written to a user's file.** An agent's
  hooks are the one exception, written only on the user's click
  (agents/hook-files.md).
- **The helper sits behind a symlink each launch points at its own build's**, so
  a moved bundle breaks no hook line.
- **Ours is the only shell integration in a pane**: two printing marks from
  their own hooks fought over the prompt. develop/dependencies.md has the
  licence of Ghostty's.
- **Ghostty's manual-integration lines find files that do nothing.**
  `GHOSTTY_RESOURCES_DIR` names our folder in every shell, and the line Ghostty
  documents for a manual setup sources a script from it; the bundle has a
  stand-in in each place, the real scripts being GPLv3 and the marks ours.
- **A shell that replaces itself keeps the integration.** The new shell would
  otherwise read only the user's files, and the pane's last report would be
  `running` for good. **`exec "$SHELL"` counts**, the reload pyenv, rbenv and
  nvm document, though the words reach the hook unexpanded.
  - zsh points `ZDOTDIR` back at ours for an interactive `exec zsh` or omz's
    `reload`; `-f`, `-c` or a script read no `.zshrc` to hand it back.
  - bash cannot be handed `--init-file` through the environment, so the DEBUG
    trap execs a plain `exec bash` as a tab's bash is started, only where the
    target is there, a failed exec in a trap ending the shell.
  - fish's preexec execs a plain `exec fish` with `-C`, as a tab's fish is
    started.
  - Cost: an exec with a redirection or another flag runs as typed, without the
    integration.
- **No shell reports a start for an exec of a shell left at its prompt**,
  `exec zsh -f` from bash or `exec bash --norc` from bash itself: the pid stays,
  nothing in the new shell reports, and the pane would read Running until it
  closed. An exec given a command, `-c` or a script, keeps its start, as any
  other exec's does: the pid ends when the command does, and an exec'd agent is
  named by it.
- **Such a line is marked as a prompt, not as a command's output.** The daemon
  reads a start from `133;C` too, so zsh and bash send `133;A` in its place, and
  fish, whose own `133;C` is out before our hook runs, sends the `133;A` after
  it, which takes the start back. `133;I` follows, an input that ends with its
  line. With no mark, or `133;A` alone, everything the new shell printed counted
  as one long prompt, and a resize cleared it for a shell that never redrew it.
  Jump to prompt stops where the new shell began.
- **A flag's value is no script**: `-o`, `-O`, `--rcfile`, `--emulate` and
  fish's `-C`, a line run before its prompt; exec's own `-a` names the process.
  Cost: a value flag missing from the list reads its value as a script and
  starts, and zsh's `-C` is taken for fish's, so `exec zsh -C x.zsh` starts
  nothing. bash splits the line at spaces, following quotes only to skip one.
- **A command starting carries its first word where that names an agent**, so an
  agent typed at a prompt with no hooks installed is marked
  (agents/board-and-pane-rows.md). bash's word is already alias-expanded; zsh is
  handed the line as typed and the expanded one, and the expanded one is read,
  or an alias left the pane a plain shell.
- **Every shell ends a command with its status** (`133;D`), bash too, as the
  daemon reads a pane's state from the marks (terminals/sessions.md). All of it
  only where the terminal names itself, half a set opening a prompt that never
  ends; bash's hooks run for its marks with no helper. Cost: no click-to-move on
  the later lines of a multi-line buffer.
- **zsh and bash wrap `sudo` and `ssh` where those features ask**, as Ghostty's
  own zsh integration does: `sudo` keeps the bundled `TERMINFO`, root's terminfo
  having no `xterm-ghostty`, and `ssh` sends `xterm-256color`. A user's own
  function by either name is kept.
- **Cost: `ssh-terminfo` installs nothing on the host**, only sending that TERM
  as `ssh-env` does. Ghostty installs the entry and remembers each host through
  its own CLI, which the bundle does not carry.
- **`ssh-env` sends `COLORTERM` by SendEnv, not Ghostty's SetEnv**: ssh keeps
  the first SetEnv it reads, so ours dropped each one in the user's config.

## The prompt and its marks

- **A click in the prompt moves the cursor because the prompt claims it.** The
  engine answers a click only for a shell whose prompt mark says the line is
  editable, over cells an input mark covers.
- **The zsh claim rides at the front of the prompt string**, expanded last and
  on every redraw, so a prompt framework rebuilding it in a hook cannot leave
  the claim out; bash writes the whole set itself and prints its start mark, or
  readline edits at the wrong column.
- **zsh's command end is the first prompt hook and its marks the last**: a slow
  theme hook was billed to every command, and one a deferred loader added after
  ours rebuilt the prompt without the marks.

## The reporting line

- **The reporting line is built without anything the user's locale decides.**
  The duration is integer milliseconds with the point written by hand. A float
  format took a comma region's separator, the field was not JSON, and the pane
  sat on Running until the next command. A locale prefix on the print cannot fix
  it, zsh setting its locale once at startup and the blanket variable outranking
  the numeric one anyway.
- **Clamped at zero for the same reason**: a zero-padded negative prints its
  sign, so a clock stepped back over a sleeping laptop broke the line as a comma
  did.
- **The worktree path is escaped on the zsh-built line**: git refuses a control
  character in a branch name but not in a parent directory, and a raw tab or
  newline made every line from that tab unparseable, in silence.

## zsh

- **A session starts with no `ZDOTDIR` of the user's**, as a stock terminal
  does, unless the app's own environment has one, as after a launch from a
  shell; that one is handed on for ours to chain to.
- **The captured login environment does not hand one in**: ours would then
  source that directory's copy in place of the home one, skipping the file that
  set it. Cost: a `ZDOTDIR` set system-wide redirects zsh past our files, as
  past any, and that tab has no hooks.
- **macOS's `/etc/zshrc` names the history file after `ZDOTDIR`**, and runs
  while it is still ours, so our `.zshrc` moves a history file inside our
  directory back to where the user's shell would have put it, before their own
  file can set another.
- **zsh sends no start for a line that replaces it**, as bash and fish re-exec
  before theirs: the new zsh never finishes that line, so the pane read Running
  until the next command ended.
- **zsh's send keeps `REPLY` local**: `zsocket` answers in it, so every report
  left a `read`'s line as a descriptor number.
- **zsh splits the typed line into a real array first**, its word subscript
  taking characters rather than words for a bare path, which came out empty.
- **A zsh hook returns 0 and counts words under zsh's own options.** Under a
  user's `err_exit` a hook returning 1 ended the shell at its first prompt, and
  under `ksh_arrays` the word list began at 0 and the agent's name was lost.
- **zsh titles a pane and shapes its cursor as Ghostty's own integration does**,
  each only where the user's `shell-integration-features` ask, which Ghostty
  exports whatever the integration setting. bash shapes no cursor.
- **The cursor follows a keymap change through zle's hook widgets**, chained
  rather than set, and stands back where the user has a keymap widget of their
  own: oh-my-zsh's vi-mode and prezto draw their own shapes there, and ours
  running after theirs overdrew them.
- **zsh reports its directory at each prompt and on every `cd`**, so a command
  after `cd x &&` resolves paths from the new one. Raw, in Ghostty's
  `kitty-shell-cwd://` form: percent-encoding tripled a long path past the 2 KB
  Ghostty reads it into. A directory holding a control character, able to end
  the sequence early, is reported as unknown; unreported, the pane resolved
  links from the directory before it.
- **Only after a first prompt**, so a `zsh -c` a hook runs in prints nothing
  into the output the hook is judged by.
- **zsh on Linux reports through the helper**: Linux blocks `zsocket`'s connect
  on a full backlog where macOS refuses it, and the helper gives up after 2 s.
  So does zsh on macOS where the socket's path is over 103 bytes: `zsocket` cuts
  it there, and the helper has a way round (develop/state-on-disk.md).

## fish

- **fish is told through `-C`**, a line it runs once its own config has, as bash
  is told through `--init-file`. Ghostty's route, a `vendor_conf.d` reached
  through `XDG_DATA_DIRS`, would be inherited by every child unless taken back.
- **fish 4 writes every terminal mark itself**, the click claim, directory and
  title included, so the fish file adds only the cursor's shape and the `sudo`
  and `ssh` wrappers in a Ghostty pane.
- **Cost: a fish before 4.0 writes no marks, and before 4.1 no click claim**,
  and fish titles its pane whatever the `title` feature says.
- **The fish cursor stands back under fish's vi mode**, whose own handler draws
  a shape for every mode and would be overdrawn by ours.
- **fish's re-exec with a job running keeps fish's rule**: on a terminal fish
  refuses the exec, then lets the next line's through and hangs the jobs up; off
  one it lets the first through. Ours went past the refusal and orphaned the
  jobs; standing back from both, the second started a plain fish. No suite test
  runs the fish that replaces ours: piped input is read ahead by the fish it
  replaces, and under `script` fish drops what was typed before its prompt, so
  the terminal half is checked in a pty by hand.
- **fish reports nothing for a line holding only a comment**, whose postexec
  repeated the last command's status, so a comment after a failure failed.
- **Each fish report launches the helper**, two a command, the 9.4 ms a command
  bash's relay saves. fish opens no socket and holds no descriptor a relay could
  read, and a job of ours in the background would be the one a bare `fg`
  resumed.
- **fish's own tokenizer reads the agent's word**, quotes off
  (agents/board-and-pane-rows.md). An abbreviation is expanded before the event
  fires. Cost: an `alias` is a fish function, and the word typed is its name.
- **fish runs its postexec for `exit`**, so `exit 3` reports a failure, and the
  exit event then sends idle, ending the session as zsh's does.
