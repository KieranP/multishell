# Shell integration

What a shell reports, through the integration injected into zsh, bash and fish.
Newest at the bottom.

- **Shell integration is injected, never written to a user's file.** An agent's
  hooks are the one exception, written only on the user's click
  (agents/reports-and-hooks.md).
- **The helper sits behind a symlink each launch points at its own build's**, so
  a moved bundle breaks no hook line.
- **The engine's own shell integration is off** (`shell-integration = none`), so
  ours is the only one in a pane; two integrations printing marks from their own
  hooks fought over the prompt. develop/dependencies.md has its scripts'
  licence.
- **bash is started straight, named without a dash**, as `--init-file <ours>
  -i`: a login bash skips `--init-file`. Swift went through `sh` only because
  libghostty ran a command as `exec -l`.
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
- **bash 5.1 made `PROMPT_COMMAND` an array**, so a user's array gets ours as
  elements; before 5.1 bash runs only element 0, so the string form goes there,
  or an array in the rc file silenced every hook.
- **Our `PROMPT_COMMAND` is never exported**: a profile's `export` handed it to
  every child bash, which has none of its functions and complained at each
  prompt.
- **Our first `PROMPT_COMMAND` entry is `_multishell_precmd && :`**: it hands
  the command's status back for the user's entries, and as a plain entry that
  status ended a `set -e` shell at the prompt after any failure, a Ctrl-C
  included. errexit does not reach the left of `&&`.
- **A bash prompt hook reading `PIPESTATUS` sees our entry's**, which runs first
  for `$?`. Owner's choice, 2026-11-14: replaying a pipeline's statuses would
  cost a subshell per stage at each prompt after one.
- **It goes back in front at each prompt**, where zsh's precmd hook is put once
  at startup: a `.bashrc` sourced again puts its prepended entry first, which
  ours then read the status of. Not in front of bash-preexec's, which reads
  `PIPESTATUS` there, and before 5.1 into element 0, the only one bash runs.
- **The arm goes back last at each prompt**, behind only bash-preexec's: an
  entry a `.bashrc` sourced again appended ran armed and was reported as a
  command at every prompt. **One that set `PROMPT_COMMAND` outright has ours put
  back by the DEBUG trap**, the prompt's own repair having gone with them. Cost:
  bash has read the prompt command by then, so for one prompt the appended entry
  is still reported, or a finish goes unsent.
- **bash-preexec's counts only as an exact `__bp_interactive_mode`**, a line or
  element of its own straight after the arm's: an append on its line, or into
  the arm's element, ran after the arm and took it at every prompt.
- **An array is told by a second element being set, never by a count**: under
  `set -u` bash calls a scalar's count unbound, and the arm died unarmed with an
  error at every prompt.
- **A readonly `PROMPT_COMMAND` is left alone for good**, found once: the DEBUG
  trap's repair failed and complained at every command. Cost: that tab reports
  nothing, as before.
- **An unset `PROMPT_COMMAND` reads as empty**: the failing `declare -p` of one
  ended a `set -e` shell at startup, or at the command after an `unset`.
- **The user's DEBUG trap's status is ours to return**: under `extdebug` a
  non-zero one skips the command, and returning our own ran it. A skipped
  `exec bash` is not re-execed either.
- **A shell that replaces itself keeps the integration.** The new shell read
  only the user's files, so the pane's last report was `running` for good. zsh
  points `ZDOTDIR` back at ours for an interactive `exec zsh` or omz's `reload`;
  `-f`, `-c` or a script read no `.zshrc` to hand it back. bash cannot be handed
  `--init-file` through the environment, so the DEBUG trap execs a plain
  `exec bash` as a tab's bash is started, only where the target is there, a
  failed exec in a trap ending the shell. fish's preexec execs a plain
  `exec fish` with `-C`, as a tab's fish is started. Cost: one with a
  redirection or another flag runs as typed, without. **`exec "$SHELL"`
  counts**, the reload pyenv, rbenv and nvm document; the words being
  unexpanded, it matched neither.
- **fish's re-exec with a job running keeps fish's rule**: on a terminal fish
  refuses the exec, then lets the next line's through and hangs the jobs up; off
  one it lets the first through. Ours went past the refusal and orphaned the
  jobs; standing back from both, the second started a plain fish. No suite test
  runs the fish that replaces ours: piped input is read ahead by the fish it
  replaces, and under `script` fish drops what was typed before its prompt, so
  the terminal half is checked in a pty by hand.
- **zsh sends no start for a line that replaces it**, as bash and fish re-exec
  before theirs: the new zsh never finishes that line, so the pane read Running
  until the next command ended.
- **No shell sends one for an exec of a shell left at its prompt**,
  `exec zsh -f` from bash or `exec bash --norc` from bash itself: the pid stays,
  nothing in the new shell reports, and the pane read Running until it closed.
  An exec given a command, `-c` or a script, keeps its start, as any other
  exec's does: the pid ends when the command does, and an exec'd agent is named
  by it.
- **A flag's value is no script**: `-o`, `-O`, `--rcfile`, `--emulate` and
  fish's `-C`, a line run before its prompt; exec's own `-a` names the process.
  Cost: a value flag missing from the list reads its value as a script and
  starts, and zsh's `-C` is taken for fish's, so `exec zsh -C x.zsh` starts
  nothing. bash splits the line at spaces, following quotes only to skip one.
- **A tab's bash logs out as a login shell does**: `logout` exits and
  `~/.bash_logout` runs on `exit`, `logout` or end of input, which bash does
  only for a login shell. It runs on a pane's hangup too, as a login shell's
  does not: the HUP trap that told them apart held the signal until the
  foreground command ended, and the engine's close, the main thread with it,
  waited that long. Cost: an EXIT trap the user sets keeps the logout file from
  running, theirs replacing ours.
- **The bash init file is read in place of the rc file**, so the generated one
  reproduces a login shell's chain and reads the rc file only where that found
  no profile, which a login shell would not. Reading the rc file unconditionally
  ran it twice for everyone whose profile ends by sourcing it.
- **The debug trap and prompt command are chained to, never replaced, and the
  trap is taken back at every prompt** rather than captured once: bash-preexec
  installs its own at the first prompt, long after the rc file has returned, and
  read ours before it existed, so ours was replaced and nothing was reported for
  the rest of the session.
- **Both halves are spliced in as text, not called from a function**: inside an
  untraced function bash reports no debug trap and puts back the one set, so a
  function could neither see theirs nor install ours. Cost: a subshell per
  prompt.
- **Our trap passes `"$_"` as its last word**, bash setting `$_` to a trap's
  last word once it ends: a bare call broke `mkdir x && cd $_` in every bash
  tab, and handed bash-preexec's own `"$_"` our function's name. Theirs runs
  with no arguments of ours: it saw one, where bash gives a trap none.
- **A `bind -x` widget does not take the arm**, fzf's and Atuin's Ctrl-R running
  commands before the line they fill does. bash sets READLINE_POINT only inside
  one. Cost: bash 3.2 sets none, so there the widget still takes it. No suite
  test holds this: under `script` in the suite the reports never reached the
  fake helper, guard or not; a pty run outside it showed both sides.
- **bash-preexec's prompt entry does not take the arm.** It lands after ours at
  the first prompt, and running it took the arm meant for the command typed
  next, so an agent typed there went unreported.
- **zsh's send keeps `REPLY` local**: `zsocket` answers in it, so every report
  left a `read`'s line as a descriptor number.
- **zsh's command end is the first prompt hook and its marks the last**: a slow
  theme hook was billed to every command, and one a deferred loader added after
  ours rebuilt the prompt without the marks.
- **fish reports nothing for a line holding only a comment**, whose postexec
  repeated the last command's status, so a comment after a failure failed.
- **Theirs is unquoted before it is kept**, the print form being quoted for
  re-input: eval of a body still in its quotes runs it as one word, a line of
  shell complaint per command.
- **Our prompt hook returns the status it was given.** bash does not restore the
  last status between prompt-command entries, so a user's prompt reading it saw
  ours and every command looked successful. zsh needs none of this.
- **A command starting carries its first word where that names an agent**, so an
  agent typed at a prompt with no hooks installed is marked
  (agents/board-and-pane-rows.md). bash's word is already alias-expanded; zsh is
  handed the line as typed and the expanded one, and the expanded one is read,
  or an alias left the pane a plain shell.
- **zsh splits it into a real array first**, its word subscript taking
  characters rather than words for a bare path, which came out empty.
- **A zsh hook returns 0 and counts words under zsh's own options.** Under a
  user's `err_exit` a hook returning 1 ended the shell at its first prompt, and
  under `ksh_arrays` the word list began at 0 and the agent's name was lost.
- **The trap is disarmed before anything else runs at the prompt.** An empty
  Enter left the arm alive into the next prompt, which reported the user's own
  prompt entry as a command starting: Working until the next Enter, which then
  reported the whole idle time as its duration. zsh has no preexec for an empty
  line and never had this.
- **A click in the prompt moves the cursor because the prompt claims it.** The
  engine answers a click only for a shell whose prompt mark says the line is
  editable, over cells an input mark covers.
- **The zsh claim rides at the front of the prompt string**, expanded last and
  on every redraw, so a prompt framework rebuilding it in a hook cannot leave
  the claim out; bash writes the whole set itself and prints its start mark, or
  readline edits at the wrong column.
- **Every shell ends a command with its status** (`133;D`), bash too, as the
  daemon reads a pane's state from the marks (terminals/sessions.md). All of it
  only where the terminal names itself, half a set opening a prompt that never
  ends; bash's hooks run for its marks with no helper. Cost: no click-to-move
  on the later lines of a multi-line buffer.
- **The input mark goes on the end of a prompt only once**, our zsh hook leaving
  it off a prompt a framework already ended with one.
- **zsh titles a pane and shapes its cursor as Ghostty's own integration does**,
  each only where the user's `shell-integration-features` ask, which Ghostty
  exports whatever the integration setting. bash shapes no cursor.
- **zsh and bash wrap `sudo` and `ssh` where those features ask**, as Ghostty's
  own zsh integration did before ours replaced it: `sudo` keeps the bundled
  `TERMINFO`, root's terminfo having no `xterm-ghostty`, and `ssh` sends
  `xterm-256color`. A user's own function by either name is kept. bash never had
  Ghostty's, its tab starting through `sh`, which Ghostty does not integrate.
- **Cost: `ssh-terminfo` installs nothing on the host**, only sending that TERM
  as `ssh-env` does. Ghostty installs the entry and remembers each host through
  its own CLI, which the bundle does not carry.
- **`ssh-env` sends `COLORTERM` by SendEnv, not Ghostty's SetEnv**: ssh keeps
  the first SetEnv it reads, so ours dropped each one in the user's config.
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
- **bash reports its directory at each prompt and at the first command after a
  `cd`**, from the DEBUG trap, bash having no `cd` hook, so `cd x && make`
  resolves `make`'s paths from `x`. fish 4 reports its own. Cost: a function
  that does both waits for the prompt, bash running the trap inside a function
  only under `set -T`, which would change the user's own traps.
- **bash titles its pane by directory at a prompt, never by the command**, the
  last three parts as zsh and Ghostty do, a tab having room for the end of a
  path rather than the start. Only where the `title` feature asks: a pane with
  no title takes libghostty's from each directory report, the raw full path.
- **bash writes to the terminal on a descriptor of its own**, 61, opened on
  `/dev/tty`: the DEBUG trap runs inside a redirected block's redirect, and the
  output mark it printed there landed at the top of the file. Not 63: a process
  substitution takes the highest free descriptor under 64, and with 63 held the
  relay's pipe landed on 62 and every report fell back to a helper. It goes to
  `/dev/tty` only once a write there succeeds, a failed `exec` ending a script's
  shell.
- **Cost: no continuation-prompt marks**, which Ghostty's integration writes on
  PS2.
- **bash's start mark is printed rather than embedded**, because it moves to a
  fresh line where a command left the cursor mid-line, and inside the prompt
  string that would be a line readline had been told cost nothing.
- **Its input mark rides the end of the prompt string**, put back after any
  framework has rebuilt it, which is why the marks run last of all.
- **The reporting line is built without anything the user's locale decides.**
  The duration is integer milliseconds with the point written by hand. A float
  format took a comma region's separator, the field was not JSON, and the pane
  sat on Running until the next command. A locale prefix on the print cannot fix
  it, zsh setting its locale once at startup and the blanket variable outranking
  the numeric one anyway.
- **Clamped at zero for the same reason**: a zero-padded negative prints its
  sign, so a clock stepped back over a sleeping laptop broke the line as a comma
  did.
- **bash's clock variable carries the same separator**, so the fraction is cut
  at either one; matching a dot alone left the whole string in the arithmetic
  and reported six figures.
- **The worktree path is escaped on the zsh-built line**: git refuses a control
  character in a branch name but not in a parent directory, and a raw tab or
  newline made every line from that tab unparseable, in silence.
- **zsh on Linux reports through the helper**: Linux blocks `zsocket`'s connect
  on a full backlog where macOS refuses it, and the helper gives up after 2 s.
- **bash writes to one resident helper per shell**, `multishell relay` behind a
  process substitution, since bash 3.2 cannot open a socket. A helper launched
  per report cost 9.4 ms a command, nearly all of it launch; a pipe keeps the
  order as running inline did.
- **The relay is started in the background of the substitution**, which then
  exits. bash 4.4 and later set `$!` to a process substitution and a bare `wait`
  waits on it (`wait_for_background_pids` in bash's `jobs.c`), so a relay that
  was the substitution itself hung it for the life of the tab.
- **Each write ignores SIGPIPE for itself alone**: a write to a relay that has
  gone kills an interactive bash. The disposition is put back before anything
  else runs, or it would pass to every command the user runs. A subshell per
  write did the same at two forks a command.
- **What is put back is the handler standing at that write**, read each time.
  Read once at startup, a `trap … PIPE` set later was lost at the next report.
- **bash 5.3 reads it with `${ …; }`**, which runs in the shell: 0.14 ms a read
  against 0.47 ms. Cost before 5.3: a command substitution, a fork per report.
- **The prompt's read of the DEBUG trap keeps its fork, 5.3 included.** At the
  top level of the prompt command `${ …; }` runs the user's DEBUG trap on the
  read and captures what it prints, so bash-preexec took our read for a command.
  Cost: a fork a prompt. The PIPE read runs in a function, where it fires none.
- **A relay that exits in failure hands its pipe to a shell loop**, a helper
  launched per line. A helper older than `relay` exits 2 without reading, so
  what the shell wrote before that went nowhere, and only a later write's EPIPE
  turned it inline. Cost: lines the relay had read are lost.
- **The loop ends with the shell too**, asked each time a read waits a second.
  At EOF alone, a background child holding the pipe kept the loop's bash
  resident under launchd after the tab closed. bash 3.2 gives a timeout EOF's
  status, so a read that fails inside one tick of `SECONDS` is taken for EOF.
  Cost: a wake a second while the loop runs, and a timeout taken for EOF sends
  the rest inline.
- **The relay ignores interrupt, quit, job-control and hang-up**, sharing the
  shell's process group at the prompt, where a Ctrl-C reaches it. Cost: a
  resident process per bash tab.
- **The inline loop traps neither interrupt nor quit**: bash starts an `&` job
  with both ignored where job control is off, as inside the substitution, and
  the helper inherits that. A Ctrl-C at the prompt left the loop running under
  bash 3.2 and 5.3; one with interrupt reset to default lost every later line.
- **The relay ends at EOF or when the shell's pid exits**, whichever is first.
  bash has no close-on-exec, so every command inherits the relay's descriptor
  and the terminal one, and an editor or server started in the tab held the pipe
  open long after the tab closed.
- **Ghostty's manual-integration lines find files that do nothing.** libghostty
  exports its resources folder to every shell, and the line Ghostty documents
  for a manual setup sources a script from it; the bundle has a stand-in in each
  place, the real scripts being GPLv3 and the marks ours.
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
- **Each fish report launches the helper**, two a command, the 9.4 ms a command
  bash's relay saves. fish opens no socket and holds no descriptor a relay could
  read, and a job of ours in the background would be the one a bare `fg`
  resumed.
- **fish's own tokenizer reads the agent's word**, quotes off
  (agents/board-and-pane-rows.md). An abbreviation is expanded before the event
  fires. Cost: an `alias` is a fish function, and the word typed is its name.
- **fish runs its postexec for `exit`**, so `exit 3` reports a failure, and the
  exit event then sends idle, ending the session as zsh's does.
