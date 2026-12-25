# bash's integration

What bash alone needs of the [shell integration](shell-integration.md): no
socket, one prompt command and one DEBUG trap shared with the user's. "The arm"
is our last prompt entry, `_multishell_arm`, and the flag it sets: with it up
the DEBUG trap reports the next command and takes it down.

## Starting and ending

- **bash is started straight, named without a dash**, as
  `--init-file <ours> -i`: a login bash skips `--init-file`.
- **The bash init file is read in place of the rc file**, so the generated one
  reproduces a login shell's chain and reads the rc file only where that found
  no profile, which a login shell would not. Reading the rc file unconditionally
  ran it twice for everyone whose profile ends by sourcing it.
- **A tab's bash logs out as a login shell does**: `logout` exits and
  `~/.bash_logout` runs on `exit`, `logout` or end of input, which bash does
  only for a login shell. It runs on a pane's hangup too, as a login shell's
  does not: the HUP trap that told them apart held the signal until the
  foreground command ended. Cost: an EXIT trap the user sets keeps the logout
  file from running, theirs replacing ours.

## `PROMPT_COMMAND`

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
  nothing.
- **An unset `PROMPT_COMMAND` reads as empty**: the failing `declare -p` of one
  ended a `set -e` shell at startup, or at the command after an `unset`.
- **Our prompt hook returns the status it was given.** bash does not restore the
  last status between prompt-command entries, so a user's prompt reading it saw
  ours and every command looked successful. zsh needs none of this.

## The DEBUG trap

- **The debug trap and prompt command are chained to, never replaced, and the
  trap is taken back at every prompt** rather than captured once: bash-preexec
  installs its own at the first prompt, long after the rc file has returned, and
  read ours before it existed, so ours was replaced and nothing was reported for
  the rest of the session.
- **Both halves are spliced in as text, not called from a function**: inside an
  untraced function bash reports no debug trap and puts back the one set, so a
  function could neither see theirs nor install ours. Cost: a subshell per
  prompt.
- **Theirs is unquoted before it is kept**, the print form being quoted for
  re-input: eval of a body still in its quotes runs it as one word, a line of
  shell complaint per command.
- **The user's DEBUG trap's status is ours to return**: under `extdebug` a
  non-zero one skips the command, and returning our own ran it. A skipped
  `exec bash` is not re-execed either.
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
- **The trap is disarmed before anything else runs at the prompt.** An empty
  Enter left the arm alive into the next prompt, which reported the user's own
  prompt entry as a command starting: Working until the next Enter, which then
  reported the whole idle time as its duration. zsh has no preexec for an empty
  line and never had this.

## Marks, titles and the directory

- **bash reports its directory at each prompt and at the first command after a
  `cd`**, from the DEBUG trap, bash having no `cd` hook, so `cd x && make`
  resolves `make`'s paths from `x`. fish 4 reports its own. Cost: a function
  that does both waits for the prompt, bash running the trap inside a function
  only under `set -T`, which would change the user's own traps.
- **bash titles its pane by directory at a prompt, never by the command**, the
  last three parts as zsh and Ghostty do, a tab having room for the end of a
  path rather than the start. Only where the `title` feature asks: a pane with
  no title shows the directory it last reported, the raw full path.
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

## Reporting through the relay

- **bash's clock variable has the region's decimal separator**, so the fraction
  is cut at either one; matching a dot alone left the whole string in the
  arithmetic and reported six figures.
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
