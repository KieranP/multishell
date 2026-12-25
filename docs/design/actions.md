# Project actions

Named commands a project's worktrees keep needing, Start Server or Run
Migrations, run on request in a tab of their own.

An action runs from the play menu, the Terminal menu, the quick switcher, its
keys and `multishell actions run`. A screen reader finds Move Up and Move Down
on an action's row in Settings (appearance/screen-reader.md).

## What an action is

- **Per project only.** A command such as `bin/rails db:migrate` means nothing
  outside its repository, so there is no global list.
- **An action never starts on its own.** Starting a server when a worktree is
  created stays the post-create hook's job. So a relaunch opens an action's tab
  as a shell, the way a restored agent tab resumes rather than starts
  (terminals/sessions.md).
- **No action starts in a worktree the app is creating or removing**, as no new
  tab does; `actions run` is refused there as `tabs open` is, and both menus
  list its actions greyed. A worktree that a `git worktree add` in a terminal is
  still checking out takes both.

### The user's own and the file's

- **They are layered by name, not one list or the other.** The user's come
  first, in the order they drag on the Actions page, then the repository file's
  others in its order. An own action of a file action's name stands in for it.
  The path lists are wholly one or the other (settings/values-and-trust.md), but
  here a teammate's committed actions would all vanish the moment the user added
  one of their own.
- **The page's order is the play menu's and, on Export, the file's.** Both menus
  draw a divider between the user's and the file's where both are there.
- **Export merges the same way**, so an untrusted file's actions, which are not
  in force, are written back rather than dropped. A file of only the user's own,
  in any order, is still trusted on export.
- **An entry or a field this build cannot read goes back as written**, after the
  rest, each own action written over the entry of its name. A newer build may
  run such an entry, and it is a teammate's word, so with one there export does
  not answer the trust question for the user.
- **The file's actions wait for the yes its hooks wait for**, held against the
  same sha256 (settings/values-and-trust.md): they run in the reader's checkout.
  Until then the play menu lists them greyed and runs nothing, and `actions run`
  is refused naming the trust.
- **Until `.multishell.json` has been read, or while it will not read, a removal
  or rename moves no keys or tabs**: the file may still hold that name, and
  reading it as empty would cost every file action its keys. A project whose
  folder is missing is never read, so it stays that way all run.

## The run

- **A command runs as a hook runs** (hooks.md): sh through the login shell,
  interactive and login, `set -e`, the empty history file.
- **A command reads the worktree from variables, with no `{{}}` placeholders**:
  `$MULTISHELL_PORT`, `$MULTISHELL_BRANCH`, `$MULTISHELL_WORKTREE_NAME`,
  `$MULTISHELL_WORKTREE_PATH`, `$MULTISHELL_PROJECT_NAME` and
  `$MULTISHELL_PROJECT_PATH`. The command runs as written, so a branch someone
  pushed is never script text. Quoting a value for wherever `{{}}` sat in a
  script would need most of an sh parser: comments, heredocs, `$((1<<2))`, line
  joins and `$(…)`. Cost: the user quotes a variable as sh asks, and a value
  handed on to `sh -c "…"` or `eval` is parsed there.
- **The wrapper reports the run as a shell reports a command**, through the
  helper to the app and by OSC 133's C and D to the session's daemon. So
  working, done on exit 0 and failed otherwise, a notification, the sidebar and
  the Agents Dashboard come from the paths shell commands already take.
- **An interrupt's 130 is done**, a signal not being a failure.
- **The end carries its seconds**, as a shell's does: without them the
  notification rule would take every run for an agent's Stop and announce it.
- **The wrapper traps Ctrl+C**, so the end is still reported after the user
  stops the script; the subshell running it takes the signal as usual. Without
  the trap the wrapper would die with it and the tab stay working.
- **The script and the wrapper travel in two variables**, neither written into
  the other or into the login shell's line, for the reasons hooks.md gives for
  one.
- **A shell takes the tab once the action ends**, so the output stays readable
  and an agent can read the pane. The wrapper unsets `HISTFILE` first, or that
  shell would keep no history, and the worktree's variables a plain tab has none
  of, which would stay frozen at launch. The port and `MULTISHELL_WORKTREE_PATH`
  stay, as every pane has them.
- **An action's run is tracked apart from its tab's dot**, from its launch to
  its wrapper's end mark. The shell taking over reports its own commands to the
  dot, so a `tail -f` typed after a crash would read as the action running, and
  a restart would kill it. The run's age counts from its launch too, as the
  dot's time moves with a bell.
- **Action tabs count like agents**, on the board and in the sidebar's header,
  with Show all terminals off too. Cost: a dev server reads as working for as
  long as it runs. A card says it is an action to a screen reader and in
  `board list` and `sidebar list`, where it is neither an agent nor a plain
  shell.
- **`actions run` starts the run in the background**, as `tabs open` does, so an
  agent in one worktree running a server in another does not move the user's
  view and keyboard there.

### Running it again

- **Running it again while it runs asks to restart.** The command line refuses
  instead and takes `--restart`, as a script cannot answer a dialog. Once it has
  ended, its tab is reused without asking.
- **A pick asks before replacing a tab anything still runs in**, its own run or
  what the shell after it started, an agent idle at its prompt included.
  Replacing it unasked would end an agent and its conversation, where Cmd+W on
  the same pane asks.
- **`actions run --restart` takes `--force` over a working agent**, as every
  request over one does, the agent being what the shell after the action ran.
- **A restart is a fresh session in the old one's pane**, the daemon stopping
  the old as it does a closed tab's, SIGHUP to its process group and a kill past
  the grace. Cost: a grandchild that left the group and ignores SIGHUP outlives
  the restart, holding its port.

## The tab

- **The tab keeps the action's name** over whatever the shell after it reports
  as a title.
- **A rename carries the action's open tabs and title with it**, or a running
  server's tab would match no action and the next pick start a second one on the
  same port.
- **A restart question asked before the rename is asked again under the new
  name.** It goes once its tab is no action's or its action is out of force: a
  command cleared, the trust taken back, or the file read without it.
- **Renamed from a `.multishell.json` action's name, the file's action is back
  in force and keeps its keys and tabs.** Renaming onto a name that already
  holds keys keeps those, the renamed action standing in for the file's.
- **A tab moved to another worktree stops being its action's**: its run still
  serves the worktree it left, on that worktree's port, and the destination's
  menu would show it running. Cost: a pick in the worktree it left starts a
  second copy, which finds the port taken.
- **A removed action's tabs stop being any action's**, or the next action given
  its name would take them over, a running server included.
- **So does a tab renamed onto a name its worktree already has a tab of**, for
  the same reason.

## Menus and keys

- **The play button sits beside the ⋯ menu, never in it**, as that menu is
  shared with the sidebar's right-click and the board's cards and actions would
  crowd it. It shows in a project with no actions too, so Edit Actions… is
  always one click away.
- **Play menu rows are marked only while one has a state**, as blank marks alone
  would indent every name. A row shows its keys at the right, as a menu bar item
  does.
- **The Terminal menu's Actions submenu has an item per action** of the selected
  worktree's project, under the action's own name, since with a prefix Run Tests
  would read "Run Run Tests". That item gives an action its keys and the quick
  switcher its command, both of which read the menu bar.
- **The menu bar's action items carry no run state**, or every agent's report
  would rebuild the menu bar.
- **Keys are set on the Actions page, not Settings > Shortcuts**: Shortcuts is
  global and lists menu commands, and an action is a project's. They are stored
  with the user's project settings by action name; the file never carries keys.
- **Keys a menu command holds are refused, not taken**: the menu would fire
  first anyway. Otherwise they are judged as Shortcuts judges a command's. Keys
  a command is given later stay the action's, and its row names the command that
  now fires in its place.
- **Keys given to a second action move from the first** without asking, both
  being the same project's and the user's own.
- **A rename carries an action's keys; a removal frees them**, unless the file
  still has an action of that name.
- **Only the keys of actions in force are taken from the panes.** A row with no
  command, or a file's action deleted or not trusted, runs nothing, so its keys
  go to the terminal. They are bound again whenever that set changes: a trust
  answer, the file read again, a command filled in or cleared, a rename, a
  worktree of another project selected.
- **Keys and tabs a dropped row left under a name go when a rename takes that
  name**, or the new action would ask to restart a run not its own.

## The Actions page

- **A row not filled in runs nothing and is never exported**, and a relaunch
  drops it, a blank name or command decoding as no action.
- **A name is saved on Return or on leaving the field, trimmed**, and one
  another own action has is refused. Saved per keystroke, backspacing through
  another action's name would take its keys.
- **A row is dragged by its handle as its own type**, never text, which a name
  or command field would take as typing. Each row takes a drop over the gap
  either side of it, its line drawn only where the row would move. Dropped, it
  and the rows it passed slide to their places, or jump under Reduce Motion.
- **Add Action adds a blank row**, so there is no placeholder to delete first. A
  blank row takes no keys, so its keys cell waits for a name.
- **Rows are keyed by an id each action carries in memory**, never stored and no
  part of its equality. By index, a removal would hand an edit to the next row;
  by name, a rename would rebuild the row and Tab lose the command field.
- **`config project set` takes neither `actions` nor `actionShortcuts`**, as it
  takes no trust answers: a raw write would pass by the check on keys and the
  tabs a rename carries.

## Asked both ways

- **What a pick does with a command typed after an action ended.** Kept: the
  menu shows the action idle, and a pick asks before ending whatever runs in its
  tab. Reading the command as the action running offers to restart the wrong
  thing; reading the tab as free ends the command unasked.
- **Whether a tab moved within its project stays its action's** where the
  destination has none. Kept: any move ends it, as above, or the worktree it
  left starts a second copy.

## Reviewed and left as is

- **An action's end carries whole seconds**, as bash's does; zsh and fish send
  milliseconds. The wrapper is sh, which has no finer clock without starting
  another process. Cost: a card's tenths read .0, and a run can count up to a
  second long against the notification threshold.
- **A menu command later given keys an action holds shares them with it** until
  one is changed; the command is bound after the action, so it fires.
- **Once a run has ended, the play menu shows the tab's done or failed**, which
  a command typed in the shell after it also sets. Keeping the run's own outcome
  would need a second Done that being seen does not clear.
- **"Worktree actions" (the ⋯ menu, `worktree_menu.rs`) and project actions
  share the word.** Each is qualified where they meet.
- **Unproven: an rc file that `exec`s another program**, tmux say, before the
  wrapper's line runs leaves the action reading as running until its tab closes.
  No shell here was driven to show it, and marking the run from the wrapper's
  own report would leave a gap in which a second pick starts a second copy.
- **Unproven: a shell the action starts**, `nix develop` say, whose rc prints
  OSC 133 by hand ends the run at its first command, and a pick then replaces it
  unasked. Multishell's own integration hands `ZDOTDIR` back, so a nested shell
  never loads it, and the engine's end mark names no sender to tell them apart.
- **Unproven: a server slow to stop on SIGHUP**, Puma say, may still hold its
  port when a restart's new run starts, which then fails. Waiting for the old
  session's exit would hold every restart for it.
- **A yes given by a build that did not know actions covers a file's actions
  after an upgrade**: trust is held against the file's bytes, not the text
  shown. Asking again would need each answer to record which fields it covered,
  and actions never run without a pick.
