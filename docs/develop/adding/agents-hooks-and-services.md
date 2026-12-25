# Agents, hooks and services

What adding an agent, an editor, a service, a hook stage or an agent's hooks
needs beyond what the compiler asks for. Paths are from `crates/`.

## Agents and editors

- **An agent is a row in `AGENTS`**, in
  `multishell-core/src/integrations/agents/catalogue.rs`, with an id constant in
  `integrations/agents.rs`. Detection, the pickers and the words for its program
  follow from the row. An id is saved in state files, so it never changes.
- **How it takes its task and resumes is read from the CLI's own `--help`.**
  Nothing checks the row against a newer release.
- **Give it a row in COMPAT.md's tables**, the only place a user reads what the
  app does with it.
- **Its mark may be `AgentMark::Monogram`**, two letters, until someone draws
  one. A drawn mark is an `AgentMark` case, its arm in
  `multishell/src/agents/mark.rs`, and in `multishell-ui` an `Icon` in
  `icons.rs` and the SVG in `resources/icons/marks/`. GPUI masks an SVG and
  paints it one colour, so a mark that needs two must be told apart by shape.
- **Its colour is a `ui.agent_marks` key in every built-in theme**, empty where
  the project's mark has no colour of its own.
- **A one-shot run, for Auto Rename**, is the row's `one_shot`: flags that run
  one prompt with no tool able to write, how the prompt goes, its model and
  effort flags, and each model's efforts. Get the first wrong and a rename edits
  the user's worktree. The tests in `agents/one_shot.rs` pin each agent's
  arguments.
- **Removing an agent adds its id to `RETIRED_IDS`**, in
  `integrations/agent_ids.rs`, or a state file naming it says at every run that
  the agent is not installed.
- **An editor is a row in `integrations/editors.rs`.** It opens by its command,
  by its bundle identifier on macOS, or by either. `place_syntax` is how its
  command takes a line and column. Opened by its bundle identifier it takes
  none, so an editor with a command should name it.

## Pull requests and CI

- **A service is a `ServiceIntegration` case** in
  `multishell-core/src/model/settings/choices.rs` with its tool's name, then in
  `multishell-services` its `ServiceTool` in `tool_statuses/`, its reads in a
  module of its own, and a place in `ProjectTools` and `ProjectRead`. What only
  the checkout says of it goes in the daemon's `RepositoryFacts`. The app needs
  its toggle on the project's Integrations page, its captions in
  `settings/host_tools.rs` and its name in `services.rs`.
- **A project is read from exactly one pull request host and one CI service.**
  `ServiceAnswers` has a field for each, so a second of either first needs a
  rule for which one a project uses. Decide it before asking either whether the
  repository is its own.
- **Reads go through the service's own command line tool**, for its log-in, and
  are paced by `multishell-services/src/watch.rs`. Give it a stand-in too, as
  both have, or screenshots and scripts show the page empty.

## Worktree stages

- **A hook stage** is a `HookStage` case in `multishell/src/worktrees/hooks.rs`,
  the call in `creation.rs`, `setup.rs` or `removal.rs` in its place, a `Stage`
  for the pane to show, and an editor on the project's Hooks page.
- **Four questions about a `Stage` are `matches!` lists**, which the compiler
  does not ask about a new case: `is_creation`, `outlives_the_record`,
  `holds_back_first_tab` and `is_cancellable_from_sheet`. A setup stage left out
  of `holds_back_first_tab` has the first shell start while it still runs. A
  removal stage left out of `outlives_the_record` loses its row as git drops the
  record.
- **A failure says what is still on disk**: a `RemovalRefusal` in the daemon
  where git or the Trash would not, worded in `alert_words.rs` with the path,
  since the user has to finish the job by hand.
- **A list of files a new worktree is given** is a `FilePlacement` case in the
  daemon's `worktrees/file_lists.rs`, a setting, a `Stage` and an editor on the
  Hooks page. If a repository may ship it, it names paths on the reader's disk,
  so it is trusted and confined as well: state-settings-and-command-line.md.
- **A variable a hook receives** is a `HookVariable` case in
  `multishell/src/worktrees/hooks.rs` and a place in its `ALL`, which the Hooks
  page lists. It takes its name from a `WorktreePlaceholder`, so an action reads
  the same value by the same name.
- **A placeholder an agent's flags may use** is a `WorktreePlaceholder` case in
  `multishell-core/src/model/worktree_placeholder.rs`, with its value in
  `PlaceholderValues`. The settings rows name one as an example and no page
  lists them, so nothing tells a user a new one exists.

## An agent's hooks

- **An integration is a row in `INTEGRATIONS`**, in
  `multishell-daemon/src/agent_hooks/catalogue.rs`, with its file, its format
  and its events. Every trait of `AgentHookIntegration` defaults to no, so
  nothing forces the ones below.
- **Every agent with events needs the one that starts a turn.** Most agents fire
  no hook on an interrupt, and the workers it killed send no stop, so the next
  prompt alone clears them.
- **An event's timeout goes below five seconds where the agent caps it**, as
  Codex does its exit events at three, or it warns at every start.
- **A payload names a worker by id and type**, or in that agent's own spelling,
  which needs a line in the payload reader. A start or end that names none still
  counts as one, in an unnamed place.
- **Say whether it takes a turn when work it left out ends** (`resumption`), and
  which kinds of work wake it. An agent that does, left at the default, is Done
  at its last worker's end and again when the woken turn stops
  (design/agents/background-work.md).
- **Say how to know the shells it left running.** One whose Stop does not list
  them needs a `background_shell_marker`, text only such a shell's command line
  holds, or a pane waiting on the shell goes Done early.
- **The traits about a transcript are read only in Claude's format.** Another
  agent needs a reader of its own before it can say yes to one.
- **An agent whose payload names no event** needs a `PayloadSpelling` case,
  which puts `--event` on its hook line. At the default every payload reads as
  none, and the hook reports nothing and still exits 0.
- **An agent that keeps named sets of hooks in a user's file** takes
  `Format::NamedHookSet`. Ours is the section with our name, and its `enabled`
  is kept through an update.
- **An agent with no hooks needs a plugin**, as OpenCode has in
  `multishell-daemon/resources/opencode/multishell.js`. It reports through the
  helper's flags: a worker with the worker that launched it, a turn's start, and
  at a Stop that resumes what is still out. A file that is ours alone is written
  whole and deleted to remove.
- **An agent must be in the catalogue to be offered hooks**: the Agent hooks
  page lists those detection found on the PATH and those with our hooks in their
  file.
