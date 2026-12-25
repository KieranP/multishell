# Reports and each agent's hooks

What the socket accepts, and what each agent's hooks are asked and how they are
read. [hook-files.md](hook-files.md) has the files they are written in.

## What the socket accepts

- **Reports come over a Unix socket, sent by the `multishell` helper.** A URL
  scheme would activate the app dozens of times a minute. Netcat would leave the
  quoting and each agent's mapping to every hook line.
- **Fields are only ever added.** A report naming an unknown session is dropped,
  not matched by directory.
- **Every string is limited in length**, as any process of the user's can write
  a line. An id, agent or command word past the limit is dropped, not cut, as a
  cut one could name something else. Text only shown to the user is cut. A
  duration outside zero to a week is dropped, as no real command gives one.
- **A report naming only a directory marks the deepest worktree containing it**,
  as an agent started in a subfolder names that folder, and in a nested worktree
  the inner one is meant.
- **A report's directory is given a quarter second to resolve its links**, then
  taken as written and tried again once it answers. A mount that has stopped
  answering so holds up no other worktree's dot. For the same reason each
  worktree's resolved path is kept rather than worked out per report.
- **The daemon polls the pid a report names**, to clear a Working the agent
  never took back.
- **A report naming the daemon's own pid is taken as naming none**: the helper
  walks up past the shells to find the agent and stops short of the daemon, but
  an older helper at a bare prompt walks on to it, and that pid never goes.
- **A report carries only what the app cannot see**: how long a command ran, so
  a fast one posts no banner; the agent, as it is usually started by hand; and
  what only the agent knows of its workers and conversation.
- **A report opens no tab, runs no command and types nothing at a prompt**; a
  command-line request may do all three (agents/command-line.md).
- **Shell reports never go in the background**, or a fast command's finished
  overtakes its started (terminals/shell-integration.md).
- **A launch that cannot serve the socket, link the helper or write the shell
  integration says so and goes on**, as the terminals work without them. Each is
  tried whatever became of the others, and the first failure is told. A second
  copy of the app says only that it is one.
- **A daemon that did not start is told too**, as no terminal can open without
  it.

## What the agents share

- **The agents share one hook line and one parser**, apart from Antigravity,
  whose payload has its own reader.
- **Only the last month of each agent's releases is supported**, so a feature
  every release of that month has is used with no branch for older ones. The
  helper's own protocol is not limited so.
- **Claude Code is supported from its current release only**, 2.1.337 on
  2026-12-05, as it updates itself. A hook event it has added is written though
  an older Claude would show a dialog about it at its start.
- **Each is asked in its own spelling**: Codex has a permission request where
  Gemini has a notification, Claude has both and is asked for both, and Copilot
  is asked in the spelling whose payload names its event.
- **A failed tool call is Working, as a finished one is**: the agent reads the
  error and carries on. Claude and Copilot send a failure as an event of its
  own, so it is asked for too, or an approved call that failed would leave the
  dot Waiting until the next call. Codex's PostToolUse and Gemini's AfterTool
  fire on a failure as well.
- **Copilot's error event is not asked for**: it also fires for errors the agent
  recovers from, and a red dot for one of those is worse than none.
- **No agent is recommended**, as the app is for whichever agent the user
  already chose. Cost: a machine with none installed gets an empty picker and no
  help filling it.

## Waiting for the user

- **Four events are narrowed**, "the agent raised a notification" not being "the
  agent is waiting".
- **Copilot raises a notification when a background shell finishes** as much as
  when it needs an answer, so ours asks for the two types that are questions.
- **Codex has no notification, only a permission request that fires before it
  decides whether anyone need answer.** It counts as waiting only in a mode that
  stops for the user, or under full auto every tool call would post a banner. An
  unknown mode is taken to stop.
- **Claude's permission request is narrowed by mode the same way**, except that
  its `auto` mode counts as waiting: there Claude runs the hook only once its
  classifier has decided to ask (2.1.332).
- **Claude's notification carries many types on one event, and the ones that
  only announce are left out by name.** One of them, the idle prompt, lands on
  top of the Done the same turn has just reported. Everything else counts as
  waiting, so a question Claude adds later raises a dot. So does a type saying
  the task will not go on without the user, such as a usage limit reset waiting
  for Return.
- **The type is read from the payload, not asked for by the event's matcher**: a
  matcher is written into the settings file, so a change to it would reach only
  installs made after it.
- **A prompt of Claude's reports twice.** The permission request moves the dot
  at once with no banner. The notification comes six seconds later, only if the
  user has not answered, and raises the banner with the wording, which the
  request lacks. With the notification alone a quick prompt would never move the
  dot and a slow one would move it late.
- **Those six seconds are Claude's own rule for when a prompt is worth an
  interruption.** In general a dot moves silently where another report about the
  same thing will raise the banner.
- **Claude, Codex, Copilot and Gemini do not report the answer to a permission
  prompt**, so the dot stays Waiting until the next tool call or the end of the
  turn: an approved call taking minutes holds it that long. Cost: Gemini
  declined at its prompt fires neither AfterTool nor AfterAgent, so its Waiting
  stands to the next prompt or a Clear.
- **Claude's PermissionDenied event does not report the user's refusal**: it
  fires only for a call the auto mode's classifier turned down.
- **Copilot's permission request is not asked for**: it fires before Copilot's
  own rules run, with a payload that never says the mode. Codex's request is
  already the immediate one, and Gemini's notification has a single type.
- **A question of Claude's is told from a permission by its transcript**: the
  question tool goes through the permission dialog, whose notification says
  "Claude needs your permission" and names no tool. The app gives the question
  its own words. Only Claude's transcript is read, though Copilot sends the same
  type.
- **Claude's MCP request reports twice as its permission request does**:
  `Elicitation` moves the dot at once and silently, and the `elicitation_dialog`
  notification six seconds later raises the banner. No mode answers one, so it
  is not narrowed by mode.
- **ElicitationResult is the answer a permission never sends**, so an MCP
  request's Waiting clears when the user answers, not at the next tool call. Esc
  on an MCP task's question, which defers it (2.1.325), sends none, so Waiting
  holds until the next tool call; the question is still open.
- **Cost: Claude waits for its Elicitation hooks before it shows the dialog**,
  so an app that has hung delays the question by up to the hook's timeout, five
  seconds. Read from Claude 2.1.292's binary.
- **The other agents have no MCP request event**: Codex handles one with no
  hook, Gemini's MCP client cannot receive one, and Copilot's arrives as the
  notification already asked for, with no answer event. Read from Codex 0.160.0,
  Gemini 0.46.0 and Copilot 1.0.91.

## Claude

- **Claude's `Interrupt` and its `/clear` session end report an Idle that keeps
  background work**: either clears the turn, and the agents and shells it
  launched run on (agents/subagents.md). Any other session end, a quit, a logout
  or `/resume`, clears the background work too. Whether that work outlives
  `/resume` has not been probed.

## OpenCode

- **OpenCode runs no command for an event, only plugins**, so it gets a plugin
  that calls the helper as any script would.
- **OpenCode alone says a permission was answered**, allowed or denied, so its
  pane clears Waiting on the answer rather than at the next tool call.
- **Its permission hook is deliberately not used**: `permission.evaluate` runs
  for every check, answered or not, and would repeat a prompt the event bus
  already reports.
- **Cost: the plugin is JavaScript running inside the user's agent**, so it must
  never throw or hold the agent up, and it follows OpenCode's plugin interface
  as that changes.
- **The plugin's source is built into the daemon and the helper**, as either may
  write it, on whichever host the agent runs.

## Antigravity CLI

- **Antigravity CLI is an agent of its own beside Gemini CLI.** Google stopped
  serving Gemini CLI on personal plans on 2026-06-18, but Standard and
  Enterprise licences and API keys still reach it, so both are kept.
- **Its hooks go in `~/.gemini/config/hooks.json`**, Antigravity reading none
  from its settings file, as sets of hooks by name. Update keeps our set's
  `enabled` as it found it, so a set the user switched off stays off.
- **Its payload names no event**, so the hook line does with `--event`. Its hook
  runs in the folder that holds its file, not the project's, so the directory
  comes from the payload's `workspacePaths`. Read from a probe of 1.4.8.
- **Its timeout is in seconds**, unlike Gemini's milliseconds: Antigravity's
  hooks page gives seconds with a default of 30, and the probe's hooks, given 5,
  ran their whole process walks, which a 5 ms limit would have killed.
- **None of its hook events says it waits for the user.** PreToolUse fires
  before the approval prompt and nothing after it, so by its hooks a pane shows
  Working through a permission prompt. Antigravity does say waiting through OSC
  7501, which it sends as the daemon answers its check, and those reports then
  decide the dot (agents/program-status.md). Read from 1.5.3's binary.
- **Each model call is taken as a turn start**, as PreInvocation fires per call.
  Antigravity has no worker the roster counts, so a start mid-turn clears
  nothing.
- **PostToolUse is not asked for**: a backgrounded command's arrives as it
  exits, after the turn's Stop, and would put a finished pane back to Working.
- **No background shell or subagent is counted**: no event names a subagent, and
  what a backgrounded command's process looks like is unread. A pane waiting on
  one goes Done at the Stop.
- **A hook printing nothing and exiting 0 lets the tool run**, and one exiting 1
  after a tool is logged, both seen in the probe.
- **Auto rename runs it once as `--mode plan --print=<prompt>`**, with the
  models and efforts the 1.4.8 binary names. Cost: plan mode makes no edit but
  no flag takes a tool away, and the list of models is not checked against
  `agy models`, which reads the account.

## Reviewed and left as is

- **Antigravity's directory is the first of `workspacePaths`, over the tab's
  worktree**: a report from a tab names its session, which decides the pane; the
  directory places only one naming none, and Antigravity lists the workspace it
  started in first.
- **A named set's `enabled` handled in `hooks_object`, `is_left_empty` and
  `replacing_ours`**: moving the drop from `removing` to Remove is another shape
  for the same tested behaviour, so it stays.
- **A switched-off Antigravity set still reads as current in Settings**: Update
  keeps the switch as the user left it, and a state of its own for a
  switched-off set is a feature, not a fix.
- **An Antigravity payload that is not a JSON object reports nothing**: the
  probe of 1.4.8 saw an object on every event, and a report made up from the
  hook line alone would be a guess.
- **Antigravity's Stop `fullyIdle` is not read**: the probe saw it true on every
  Stop, and what false would mean is unread, so a Stop is Done by its reason
  alone.
- **`our_group` decides a named set's entry shape beside the format switches**,
  as it is the one place both the write and the merge take an entry's shape
  from, so the merge cannot write a shape the write does not.
- **Other Antigravity products firing our hooks**: unread whether any read
  `~/.gemini/config/hooks.json`; a run outside a pane reports by directory, as
  every agent's does.
- **A relative or `~` `CLAUDE_CONFIG_DIR` is taken as written**: unread how
  Claude resolves one, so the app does not guess a base for it.

### Asked both ways

- **Antigravity's Stop is listed three times under reported names, and
  `hooks_object` writes each name once**, rather than one Stop whose state
  follows the payload's reason. Every event keeps one state, as the other
  agents' do, and every install test covers the skip.
- **`hook_line_names_event` is a match, not a comparison with Antigravity**, so
  whoever adds a spelling has to answer for it.
