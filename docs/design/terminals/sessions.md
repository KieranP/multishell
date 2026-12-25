# Session state, launch and environment

What a shell is launched as, and what its state means.

## A terminal's state

- **A terminal's state comes from what runs in it.** The engine cannot say a
  command is running, so engine activity means only what a dot means, that
  something happened here. Working and Waiting come from reports alone.
- **An exit code above the signal boundary is a signal**, usually an interrupt,
  not a failure.
- **Done is about the user, so being seen clears it**: the focused pane of the
  tab in view, with the app in front and its window not wholly covered. A pane
  can be focused for hours with the window behind another app, or minimized
  while the app keeps the menu bar. The keyboard may be in a field or in
  Settings, beside which the pane is still read.
- **Not every pane on screen counts as seen.** A split's other pane and the
  other group's tab are in view and not looked at; clearing on the worktree's
  selection took a finished agent's dot away before anyone read it.
- **The banner keeps the wider notion**: any pane on screen raises none and
  loses one it had. So a Done can stand on a pane in view with no banner, and
  the two never disagree about an off-screen pane.
- **Working and Waiting are about the process**, so they stay while the user
  looks.
- **Failed survives being seen and the process dying.** A glance is not acting
  on a failure, and the thing that failed is gone by definition. Cost: a failure
  nobody deals with holds its dot until the shell is closed, which is the point.
- **An interrupt sends no stop**, so reports carry a pid the app polls. No
  timeout, a long task not being a stale one. Cost: closing a pane whose agent
  is working asks first (agents/background-work.md).
- **The shell's own end-of-command outranks a report**, whatever was in the
  foreground having returned (agents/background-work.md,
  agents/board-and-pane-rows.md).
- **A shell's state comes from its marks**, read by the daemon: an output start
  is Working, an end Done or Failed by its status, and a prompt over a command
  that never ended takes Working away. The helper's reports add the agent, pid
  and duration. The daemon keeps the state for every client, each telling it
  when it shows the session in a pane being looked at.
- **A command's end code outside 0 to 255 is a failure**, as in Ghostty, and one
  that is missing or is no number is a success.

## A program that fails or ends

- **A terminal its host cannot start closes its pane with an alert**, the first
  of several speaking for the rest until it is answered. A host that is quitting
  or out of reach closes nothing, as the tab would be gone from the next launch.
  Nor does a folder that is gone: the shell starts elsewhere, as Ghostty starts
  one, so a tab outlives its drive being unmounted.
- **A program that fails as it starts keeps its pane**, with why under what it
  printed, and the next key closes it. A broken startup file otherwise takes
  every tab with it in silence. It is a status other than 0, or a signal, within
  Ghostty's `abnormal-command-exit-runtime` of the start, 250 ms unless the
  user's file says otherwise. Status 0 closes at once, but a pane under `login`
  is kept whatever its shell ended with, as in Ghostty: `login` answers 0 for
  all of them, so the notice there names no status.
- **The notice follows Ghostty's, less the command**: the shell that failed is
  the host's choice, which the app is not told. The time is measured in the app,
  from the host's answer to the exit, so a slow connection delays both alike.
- **A Mac's shell starts under `/usr/bin/login`**, as Terminal's and Ghostty's
  do, so a pane prints "Last login" and `/etc/motd` where there is no
  `~/.hushlogin`, and `who` and `last` list it. A bash with no startup files
  stands between the two for a moment, as `login` cannot be told the name a
  shell is started by.
- **`login` sets `HOME` and `SHELL` from the account**, so a daemon whose `HOME`
  is another folder, a scratch run's, starts the shell itself. So does one in a
  sandbox, which refuses `login` as setuid, a hook's or a project command's run
  and every shell on Linux, where only root may run `login`.
- **A chosen shell that is a `#!` script is given `-l`.** Every other is told it
  is a login shell by the dash its name starts with, which the kernel drops from
  a script's. A wrapper hands the flag on in `"$@"`. Cost: one for a shell that
  refuses `-l` does not start.
- **Closing a pane signals the shell's group, not `login`'s.** `login` ends as
  its shell does, so the pane waits for a shell saving its history, and one that
  ignores the hang-up is still killed.
- **A `close_surface` keybind closes as Cmd+W does**, so it asks first over a
  working agent.

## Agent tabs

- **Agents and shells are ids in the store, command lines at launch.** A newer
  build's agent loads harmlessly on an older one, and a custom shell is an id
  rather than a typed path, which would show as not installed either way.
- **An agent launches through the login shell and execs a shell after it**, so
  the agent is found on the terminal's PATH and a shell remains with the
  scrollback.
- **Its words take the drop's quoting**, an editor tab's too: the login shell
  may be tcsh or fish, which read a `!` or a backslash inside single quotes. A
  `!` in the exec's directory made tcsh stop at "Event not found" and leave no
  shell.
- **A session off disk resumes rather than starts**: four saved agent tabs must
  not start four agents. Cost: where the login shell cannot take the
  login-interactive form, as nu cannot, the agent runs under `/bin/sh` as a hook
  does, reading no startup file.
- **It resumes by the conversation its agent last reported**, where the agent
  takes an id: each one's own flag reopens the latest conversation in the
  directory, so two tabs of one agent in a worktree both came back as the later
  one, two processes writing one transcript. An id that could read as a flag is
  not kept.
- **Taken from the first prompt on, never a start, an ending or a subagent's**:
  a conversation started but never prompted may be written nowhere, and resuming
  it fails where the latest flag reopened something; an ending can land after
  the next start on /clear or /resume. Copilot's child events name the child
  with no transcript to tell it by, so its id is kept only where it is the
  conversation the pane's state took as its own.
- **Cost: OpenCode and Antigravity still resume the latest**, reporting no id
  through a hook. A tab moved to another worktree keeps its id, which an agent
  that files conversations by directory may not find there.
- **A restored agent tab with no conversation id starts afresh beside another of
  its agent in the worktree**, a split pane counting. The latest flag reopened
  the conversation the other tab resumes by id, two processes writing one
  transcript. Alone, it keeps the latest flag. Cost: two OpenCode or Antigravity
  tabs, which report no id, both start afresh.

## Auto-start and warming up

- **Auto-start opens the agent where a shell would have**, held back until the
  post-create hook ends. New Shell Tab always opens a shell, so one stays
  reachable.
- **The hook ending is what opens that tab**, wherever the user is looking, and
  in view it takes the keyboard as a new tab does. Left to the next visit, the
  tab would go by the select settings and close the Agents Dashboard, and a team
  that opens a terminal on create and not on select would get nothing.
- **Sessions warm up when visited**, a saved workspace implying dozens of shells
  at launch. A create is asked about separately from a select, and a click on
  the worktree already selected is a select, its last tab maybe closed since.
  Cost: four settings, two for terminals and two for agents.
- **A pane opened out of sight starts its shell at once**, at 800 by 600 points
  until it is first shown, so a command given to a tab nobody is looking at
  runs. `tabs open` and `panes split` answer once that shell can be typed into,
  or after 15 s without it.

## Editor tabs

- **A terminal editor opens as a tab**, one run in the background failing
  silently with no tty. Cost: a relaunch reopens the editor.
- **The tab saves its command as it was opened**, the editor's name or the
  custom line, so editing the custom command in Settings leaves open tabs alone.
  The line reads the worktree's path from a variable every pane there has, so no
  path is saved with it. A file's path no pane has, so the saved line sets it
  first, quoted for any shell. Cost: the tab fails to run again if the login
  shell changes between csh, which spells that its own way, and another.
- **A line and column go to an editor's own command, in that editor's words**,
  even where its application is installed, as `open` carries neither. Xcode,
  Nova, the custom command and an editor with no command on the PATH open the
  file at its top.
- **A terminal editor runs by its name, as an agent does**, not by the file
  detection found. Cost: a shell alias of that name wins, so with `vim` aliased
  to `nvim` the Vim choice opens Neovim.
- **That background launch captures nothing and is never timed out.** A shim can
  hold the editor open as long as the file is, so a bound would end the editor
  the user just asked for, and pipes would hold two descriptors per click for
  the life of the app.

## Banners

- **Notifications are for reports, not bells**, and nothing short: a listing is
  not news, a build is. A bell in a background tab is a dot.
- **One banner per pane, replaced rather than added to.** A request carries the
  state key as its identifier, not the thread identifier, which groups rows
  without retiring stale ones. Stacking four reports described one pane four
  times, three of them wrong by the time they were read.
- **A banner is taken back when what it said stops being true**: the state
  moving on, or the user reaching the pane. Waiting's dot survives being looked
  at, its question still standing; its banner goes, answered by the arrival.
- **Reaching it is read once per report, and both of its flags need the app in
  front.** Flags that disagreed let a turn ending in a shown pane while the user
  was in another app raise a banner and clear the dot at once, each right by its
  own rule. So returning to the app is a look; a shell exiting while the user is
  elsewhere is not.
- **Launch takes back every banner the last run left**: they describe agents its
  quit ended, and the keys a withdrawal goes by were that run's alone. Only once
  the socket is this copy's, or a copy handing over took the running one's.
- **Taking back removes the pending request too**: delivery lands a moment after
  the call returns, and a look landing in that gap left the banner arriving with
  nothing to retract it.
- **Only Done clears on the look.** Failed keeps its dot, so the banner and the
  dot say different things about one pane on purpose: the interruption spent,
  the thing to deal with still there.
- **The model keeps the keys it has posted about**, so nothing is taken back
  that was never there. Cost: a Done nobody looked at disappears when the next
  state lands, the dot being what persists.

## The environment

- **One login-shell environment is captured at launch**, agents living under
  Homebrew, npm or a version manager, none of which a Finder-launched app has on
  PATH. Past a time limit a poorer PATH beats empty dropdowns.
- **The capture prints a marker line first** and reads only what follows it. An
  rc file's greeting lands in front of the first entry: cutting at the first
  separator gave a banner an empty key and lost PATH, and a greeting shaped like
  an assignment was taken for the first variable and swallowed it.
- **The capture runs with no history file**, as a hook does (hooks.md).
- **Each pane's PATH starts with the helper's folder**, on the machine the pane
  runs on, so `multishell` there is that host's own build. First, not last: an
  app started from another build's pane inherits that one's folder, and a pane
  on a host found whatever build was installed there.
- **A helper file of another name goes by its link beside the socket.** Cargo
  builds `multishell-cli` beside the app, and on a case-insensitive disk
  `multishell` in that folder is the app, `Multishell`: typing it opened a
  second copy.
- **The integration puts it back in front after the startup files**: a login
  shell's profile runs `path_helper`, which moves `/etc/paths` ahead of an
  inherited PATH, so `/usr/local/bin/multishell` answered for whichever build it
  was installed from. Cost: an entry the user's own files put first sits behind
  ours.
- **An agent's or editor's line opens with the same reordering**, in the login
  shell's own syntax, a bash or fish login shell running none of our files. csh
  is left out: `-i -c` reads no `.login`, where its `path_helper` runs.
- **The line runs the integration's own file, so no other shell starts for it**,
  bash's written in POSIX sh so sh, ksh and dash run it too.
- **`MULTISHELL_APP_PID` is the process the shell is a child of**: the app, or
  on a host its daemon. The helper's walk up from a prompt stops there; with
  none, a report from a prompt named the app's own pid.
- **No program the daemon starts, and no application the app opens a file in, is
  given the launching shell's own session state**: mise's `__MISE_*`, direnv's
  record of what it loaded, and the session variables a Multishell pane gave it.
  `open` from a pane passes that pane's environment on, and mise in a new pane
  then rebuilt PATH from the parent's, the helper going last again; kept, the
  pane's variables sent hooks' reports to that pane and named another app's
  worktree. Their settings stay. Taken out at each start, as changing a running
  process's own environment is unsafe.
- **The app's executable hands any argument but AppKit's to its helper**, for a
  shell whose own files rebuild PATH and for `Multishell help` typed against the
  bundle. AppKit's are a single dash and a name, as `-psn_` and
  `-AppleLanguages` are, `-h` excepted.
- **Programs are told this terminal is Ghostty**, whose engine it runs, as many
  turn features on by its name: `TERM_PROGRAM` and its version, the version
  query and the device attributes all answer as Ghostty's app does. The version
  is that of the Ghostty commit the library is built from, written out in
  `terminal_identity.rs`, since the library gives only its own. It moves with
  the pin. Attribute 52, clipboard writes, is left out where `clipboard-write`
  is `deny`.
- **A Mac shell nothing gave a `LANG` gets the system's**, as Ghostty's does: an
  app opened from the Dock is given none, and programs then drop to ASCII. A
  language and region with no locale installed reads as `en_US.UTF-8`.
- **`PWD` is set to the folder a shell starts in**, or a shell started in a
  linked folder names the link's target.
- **A session's TERM is `xterm-ghostty`, with `TERMINFO` naming an entry the
  daemon writes**, so the bundle, a bare debug build, Linux and a remote host's
  panes all have it and nothing goes into `~/.terminfo`. A `term` line in the
  user's Ghostty config wins. A session whose files could not be written gets
  `xterm-256color`. A program asking the terminal its name (XTGETTCAP `TN`) is
  told that same TERM, where Ghostty says `xterm-ghostty` whatever `term` is.
- **Cost: a host reached by typing `ssh` in a pane lacks the entry**, and its
  full-screen programs refuse the terminal, unless `ssh-env` or `ssh-terminfo`
  is among the features (terminals/shell-integration.md). Ghostty's own panes do
  the same.
- **`GHOSTTY_RESOURCES_DIR` names a folder of stand-ins**, so a startup file's
  line sourcing Ghostty's integration finds a file and adds no second set of
  marks. It replaces one inherited from a Ghostty tab.

## What programs report and are told

- **A directory report naming another machine leaves the last one standing**, as
  Ghostty ignores it: fish over ssh reports the remote host's path, which names
  nothing here. No host and `localhost` count as this machine. Cost: a shell
  keeps the name it started with, so after the Mac renames itself its directory
  holds until a new shell starts.
- **A program using mode 2033 is told when its pane goes on or off screen**: a
  tab behind another, a covered detail or a hidden window is off, and another
  app in front is not. The daemon keeps what each client says and counts the
  session as on screen where any shows it, or none has said.
- **A title of 256 bytes or more is ignored**, as in Ghostty.

## Reviewed and left as is

- **A shell an agent or editor tab hands over to closes its pane on `exit`**, as
  any other shell does. Only a failure right after the start keeps the pane
  (above).
- **A bash line that is only a subshell, `(cd web && npm test)`, reports no
  start or end** (2026-11-28): bash runs no DEBUG trap for it, where zsh and
  fish run preexec. Telling it from an empty Enter by the history count misfires
  under the shared-history recipe, which rereads the history at every prompt.
