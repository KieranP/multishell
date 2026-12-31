# Flags, placeholders and the starting task

What an agent is started with: its flags, the placeholders in them and the New
Worktree sheet's task.

- **Flags are stored per agent id**, not as one line for whichever agent is
  chosen: flags are written for a particular CLI, and another will reject them.
  Cost: switching agent and back is two lines to fill in.
- **The app splits the flags into words**, rather than passing the line to the
  shell as text, so a branch with a space in it stays one argument. Quotes and
  backslashes group the way a shell reads them, so a regex keeps its escapes
  (checked against zsh with random lines). A quote left open takes the rest of
  the line, as there is nobody to ask.
- **The app lists the placeholders nowhere**: the custom command's row and the
  starting port each name one as an example, and the rest is for the
  documentation. Cost: a new placeholder reaches the docs by hand.
- **An unknown placeholder is left as typed**, so the mistake shows in the tab
  rather than an argument going missing. So is `{{port}}` in a worktree with no
  port block (worktrees/ports.md).
- **Placeholders are replaced once**, so a branch named `{{worktree}}` stays
  that text and is not replaced in turn.
- **The branch placeholder on a detached worktree is the short SHA, never
  blank**: an empty value reads as an error the agent reports, where a wrong
  name does not.
- **Flags are appended on resume too.** A tab that comes back continuing a
  session is the same tab, and the flags said how that tab is meant to run.
- **Nothing in a flag line is run by the shell**, so a branch name someone else
  pushed cannot run anything. Checked in real sh, zsh, bash and tcsh with a
  substitution, backticks and a semicolon in the branch: each arrived as one
  argument and none ran. Worktree names and paths can hold anything too. Cost: a
  `~` or a glob in a flag line is literal, so a path there needs a placeholder
  or the custom command.
- **Each word is quoted as a dropped file's name is**
  (terminals/paste-and-drop.md), in the one way every shell reads alike.
- **The custom command and the custom editor are shell text, so a placeholder in
  them reads a variable** (`MULTISHELL_BRANCH` and the rest) set in the
  session's environment. The value itself written into the line would be shell
  text too: inside the user's own quotes ours would close or do nothing, and a
  `$(…)` in a branch would run. The variable is quoted in one spelling, checked
  with hostile values in sh, zsh, bash, dash, tcsh and fish.
- **How the user's quotes are read depends on the login shell**: only fish reads
  `\'` and `\\` inside single quotes, so `'it\'s {{task}}'` is one quoted string
  there and a quote left open elsewhere.
- **A wrong guess about the quoting costs a split word, never a command**: a
  placeholder inside `$(…)` inside double quotes is read unquoted and bash
  splits it, but nothing in a value is run.
- **The flags field shows no greyed example**, which in an empty field reads as
  what the agent is already started with. The custom command's field does show
  one: empty, it starts no agent, so the example cannot be taken for one in use.
- **A project's flags are one line, not one per agent**: they override whatever
  agent the project runs. A blank line there means no flags
  (settings/values-and-trust.md).
- **Flags are not read from the repository's file.** A flag is an argument to a
  program, and what that file has run waits on the user's yes
  (settings/values-and-trust.md).
- **The New Worktree sheet's task reaches the agent as an argument after its
  flags**, the way each CLI's help says an interactive session takes a first
  prompt: the prompt operand for Claude and Codex, `--prompt-interactive` for
  Gemini and Antigravity, `--interactive` for Copilot, `--prompt` for OpenCode.
  Read from each one's `--help`.
- **An operand goes behind `--` and an option takes the task after `=`**, so a
  task opening with a dash is never read as a flag. Cost: unchecked against the
  running CLIs, as starting one would read the user's own config.
- **A one-word operand task carries a trailing space**: Claude's CLI reads a
  lone word behind `--` as a subcommand, so `claude -- doctor` runs doctor
  (2.1.295), and no subcommand's name ends in a space. Cost: Codex's one-word
  task carries the space too.
- **A line break in a task becomes a space**, as tcsh refuses one inside quotes
  and starts nothing.
- **A custom command's `{{task}}` is empty where no task was typed**, so the
  placeholder itself never reaches the shell.
- **The flags have no task placeholder**: an agent the app knows is handed the
  task already, and a flag naming it would pass it twice.
- **A task goes with the tab's first launch only** and is not saved, so a
  restored tab resumes without giving it again.
- **A tab whose agent could not start is still that agent's**, a plain shell in
  the meantime: a conversation begun there by hand is saved, and the next launch
  resumes it.
- **A restored Claude tab's `--resume` may stop on a usage dialog**: from
  2.1.325, Claude asks before resuming a conversation whose prompt cache has
  expired when re-reading it costs at least 5% of the five-hour limit. The pane
  shows Waiting, which is what it is doing, so nothing passes a flag to skip it.
- **The custom command reaches the login shell as `eval` and its line**: a
  session's first program is handed over as words, and `eval` runs text in every
  shell. Checked in sh, bash, zsh, dash, ksh, tcsh and fish with a hostile task.
  Cost: tcsh refuses a line break inside quotes, so a multi-line custom command
  would not run there; the Settings field takes one line.
- **Whether an agent is installed is asked of the project's host**, whose daemon
  reads the login shell's PATH there once a connection, so an agent installed
  since shows after a Refresh in Settings. Until it answers, a tab starts the
  agent asked for, and a missing one fails in the pane.
