# Auto Rename

Auto Rename runs an agent's CLI once to name a worktree.

- **Auto Rename runs an agent's own CLI once, not an API.** No key to store, and
  the user's own sign-in and plan pay. Cost: an agent's start-up on every run.
- **It sets the display name only**, as Rename does. The branch is what a
  remote, a pull request and every git command track.
- **Rename model and Rename effort are lists, not text fields**: a typo would
  reach the CLI and fail mid-run. Cost: each month's releases are copied into
  the catalogue by hand. Each list's source:
  - Claude and Gemini: their aliases, which follow each release.
  - Codex: the models `codex debug models` lists as visible, with each one's
    efforts.
  - Copilot: its `help config` list.
  - OpenCode: the newest models of three providers. Its own list depends on
    which providers the user set up.
  - Antigravity: the models its 1.4.8 binary names.
- **Effort is per model where the CLI says so.** Codex's gpt-5.5 takes no max or
  ultra. Whichever model is the agent's default is unknown here, so it is
  offered only the efforts every listed model takes. Copilot names one set for
  all its models, so each is offered the whole set, unchecked.
- **A stored model the catalogue has since dropped runs as the agent's
  default**, and stays listed in its picker rather than showing blank.
- **Gemini CLI and OpenCode take no effort flag**: Gemini's thinking budget is a
  setting, and OpenCode's is part of the model's variant.
- **A custom command cannot be the Rename agent**: it has no one-shot form the
  app knows.
- **The agent's tools are taken away, so the run cannot change the worktree.**
  How differs by CLI. Read from each one's `--help`, and OpenCode's variable
  from its binary. Cost: unchecked against the running CLIs, as a run reads the
  user's own account.
  - Claude: `--tools ""`, `--strict-mcp-config` with no config, and user
    settings only, because `-p` skips the trust prompt a repository's own hooks
    wait behind.
  - Codex: the read-only sandbox. It holds only Codex's shell, so the MCP
    servers are emptied as well.
  - Gemini: plan mode, which holds back tools. Cost: the user's MCP servers
    still start. A repository's own `.gemini` settings wait on Gemini's trust,
    which the run never gives.
  - Copilot: shell and write denied, built-in MCP servers off. A user's own MCP
    server is left to prompt mode, which runs a tool that needs a yes only under
    `--allow-all-tools`. Whether it runs a repository's hooks there is unread.
  - OpenCode: every permission denied through `OPENCODE_CONFIG_CONTENT`. A
    cloned repository can be anyone's, so its config and plugins are off through
    `OPENCODE_DISABLE_PROJECT_CONFIG`. Both need `--standalone`: `run` otherwise
    hands the prompt to the background service, which never sees this run's
    environment.
  - Antigravity: plan mode, which makes no edit. It has no flag that takes a
    tool away.
- **Claude and Codex keep no session of the run** (`--no-session-persistence`,
  `--ephemeral`). Gemini, Copilot and OpenCode show no such flag in their help,
  so the run stays in their history.
- **The run starts in the worktree, with `PWD` saying so.** The login shell's
  environment was captured in the home directory, and a CLI started with no
  shell between reads its project from the `PWD` it is handed.
- **The run's own hooks report nowhere** (`MULTISHELL_SOCKET` is `/dev/null`).
  With no pane the helper falls back to the app's socket, and its report, naming
  only a directory, would move the worktree's dot and post a Done.
- **The agent is given commits and staged changes, against the project's default
  branch.** Unstaged and untracked work is often half done or a stray. Merge
  commits are left out: their subjects say what came in, not what the branch
  does.
- **It is given at most 50 subjects, a diffstat of 60 files and 20,000 bytes of
  diff**, a small part of any listed model's window. Cost: git's whole diff is
  read before the cut, so a branch adding a large generated text file holds it
  in memory for the run.
- **The menu item is grey where there is nothing to name**: nothing is staged,
  and the branch is at its base's tip, has landed on it, or is the default
  branch with nothing unpushed. That is judged from what the app has already
  read, so opening a menu costs no git. The run reads it again first.
- **A merge verdict counts there only for the tip and base it was read at.** The
  next can be some time coming, and until then an old one would keep the item
  grey after a new commit or a change of Default Branch.
- **A bare repository's row never offers it**: its empty index reads as a branch
  deleting every file.
- **Before the login shell has answered, a run says the agent is still being
  looked for**, not that it is missing.
- **Styling, a label such as `Name:` and quotes around the whole reply are taken
  off it.** An apostrophe or a mark inside the name stays, so
  `'Fix user's avatar'` loses only its outer quotes.
- **A reply that comes too late names nothing**: the branch changed under the
  run, or the user named the row or has its field open, and the user's name
  outranks the agent's. The branch the agent is told is the run's own read of
  `HEAD`, as the app's list lags a checkout made in a pane.
- **A failed run shows the end of what the agent said, at most 300 characters**:
  CLIs print their banner first and the error last. Standard error and standard
  output are both kept, as a Node warning on one would hide an error on the
  other.
- **Removing the worktree or quitting stops its run**, which would otherwise
  spend the user's quota for up to 90 seconds in a directory that is gone. The
  host's daemon keeps the 90 seconds and outlives a quit, so a stop that never
  arrives still ends the run.
- **A failure stays on the row as a warning until clicked, and posts a banner
  where Failed banners are on.** An alert could land up to 90 seconds after the
  click, on whatever the user was typing by then. A failure from git's reads
  gets no banner: it comes back within a second, to the row the user is looking
  at. Cost: a worktree has one banner, so this one and a directory report's take
  each other's place.
- **A screen reader hears that the row's Auto Rename failed, and the reason as a
  hint**: 300 characters of an agent's words are too many for every visit. The
  warning is a button named Clear Auto Rename Failure.
- **A run is stopped after ninety seconds**: a long diff on a slow day takes
  tens of seconds, and past that nobody is watching the row. Cost: the limit and
  a removal's stop cover the agent, not the git reads before it, so a hung
  volume holds the row's spinner until git returns.
- **The whole run happens on the worktree's host**, with the login shell's
  environment there. A remote project's worktree is named by the agent installed
  on that host. The daemon's own environment would not do: started over ssh, it
  has few variables, and the agent's sign-in may need the user's own.

## Reviewed and left as is

- **Antigravity's `--continue` may resume an Auto Rename run**: it picks the
  latest conversation in the workspace, as read of 1.4.x. Tabs in other
  worktrees keep their own, but in the same worktree the rename may be the
  latest. Gemini, Copilot and OpenCode carry the same cost, as their runs stay
  in their history too.
